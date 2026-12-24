package org.freefall.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.image.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.util.DisplayMetrics
import android.view.WindowManager
import kotlin.math.roundToInt

/**
 * Foreground service holding the MediaProjection: reads the screen into an
 * ImageReader, JPEGs it at a model-friendly width (<= 1280 px) and hands it
 * to SessionManager, which sends the binary frame and its media.frame.meta.
 *
 * Frames go out on a 1 Hz heartbeat and on demand right after each command
 * (the brain settles a line on the first frame captured after it).
 */
class ScreenCaptureService : Service() {

    private var projection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var thread: HandlerThread? = null
    private var handler: Handler? = null

    private var screenW = 0
    private var screenH = 0
    private var density = 1f
    private var outW = 0
    private var outH = 0

    /** Last encoded frame's pixels, for on-demand re-sends on an idle screen. */
    private var lastBitmap: Bitmap? = null
    private var lastSendMs = 0L

    private val heartbeat = object : Runnable {
        override fun run() {
            sendFrame()
            handler?.postDelayed(this, 1000)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        startForegroundCompat()
        thread = HandlerThread("freefall-capture").also { it.start() }
        handler = Handler(thread!!.looper)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, 0) ?: 0
        val data: android.content.Intent? = if (Build.VERSION.SDK_INT >= 33) {
            intent?.getParcelableExtra(EXTRA_RESULT_DATA, android.content.Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_RESULT_DATA)
        }
        if (data == null || resultCode == 0) {
            stopSelf()
            return START_NOT_STICKY
        }
        startProjection(resultCode, data)
        return START_NOT_STICKY
    }

    private fun startForegroundCompat() {
        val channelId = "freefall_capture"
        val nm = getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(NotificationChannel(channelId, "Screen capture", NotificationManager.IMPORTANCE_LOW))
        }
        val tap = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = if (Build.VERSION.SDK_INT >= 29) {
            Notification.Builder(this, channelId)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
            .setContentTitle("Freefall")
            .setContentText("Screen capture is on")
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentIntent(tap)
            .build()
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(2, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        } else {
            startForeground(2, notification)
        }
    }

    @Suppress("DEPRECATION")
    private fun startProjection(resultCode: Int, data: android.content.Intent) {
        val wm = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        if (Build.VERSION.SDK_INT >= 30) {
            val bounds = wm.currentWindowMetrics.bounds
            screenW = bounds.width()
            screenH = bounds.height()
        } else {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(metrics)
            screenW = metrics.widthPixels
            screenH = metrics.heightPixels
        }
        density = resources.displayMetrics.density
        SessionManager.geometry.updateScreen(screenW, screenH, density)

        // Model-friendly JPEG: at most 1280 px wide, aspect kept.
        outW = if (screenW > MAX_FRAME_W) MAX_FRAME_W else screenW
        outH = (screenH.toFloat() * outW / screenW).roundToInt()

        val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        projection = mpm.getMediaProjection(resultCode, data)
        projection?.registerCallback(
            object : MediaProjection.Callback() {
                override fun onStop() {
                    stopCapture()
                }
            },
            handler,
        )

        imageReader = ImageReader.newInstance(screenW, screenH, PixelFormat.RGBA_8888, 2).apply {
            setOnImageAvailableListener({ reader -> onImage(reader) }, handler)
        }
        virtualDisplay = projection?.createVirtualDisplay(
            "freefall",
            screenW, screenH, density.toInt().coerceAtLeast(1),
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            imageReader!!.surface,
            null,
            handler,
        )
        handler?.post(heartbeat)
        SessionManager.listener?.onLog("capture: ${screenW}x$screenH -> ${outW}x$outH")
    }

    private fun onImage(reader: ImageReader) {
        val image = reader.acquireLatestImage() ?: return
        try {
            val plane = image.planes[0]
            val buffer = plane.buffer
            val pixelStride = plane.pixelStride
            val rowStride = plane.rowStride
            val rowPadding = rowStride - pixelStride * image.width
            val bmp = Bitmap.createBitmap(
                image.width + rowPadding / pixelStride,
                image.height,
                Bitmap.Config.ARGB_8888,
            )
            bmp.copyPixelsFromBuffer(buffer)
            val cropped = if (bmp.width != image.width) {
                Bitmap.createBitmap(bmp, 0, 0, image.width, image.height)
            } else {
                bmp
            }
            val scaled = if (cropped.width != outW) {
                Bitmap.createScaledBitmap(cropped, outW, outH, true)
            } else {
                cropped
            }
            val previous = lastBitmap
            lastBitmap = scaled
            if (previous != null && previous !== scaled) previous.recycle()
            encodeAndSend(scaled)
            lastSendMs = android.os.SystemClock.uptimeMillis()
        } catch (_: Exception) {
            // A dropped frame is fine; the next one is 1 s away.
        } finally {
            image.close()
        }
    }

    private fun encodeAndSend(bitmap: Bitmap) {
        val out = java.io.ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, out)
        // One clock: header ts and captured are the same reading, so the
        // brain's `captured <= client_ts` check holds by construction.
        val captured = SessionManager.clock.seconds()
        SessionManager.onFrame(out.toByteArray(), outW, outH, captured)
    }

    /**
     * Send a frame now (the brain settles a command on the first frame
     * captured after it). If the display produced no new buffer recently the
     * screen did not change, so the cached pixels still describe it and go
     * out again with a fresh timestamp.
     */
    fun sendFrame() {
        handler?.postDelayed({
            val age = android.os.SystemClock.uptimeMillis() - lastSendMs
            if (age >= 400) {
                val bmp = lastBitmap ?: return@postDelayed
                encodeAndSend(bmp)
                lastSendMs = android.os.SystemClock.uptimeMillis()
            }
        }, 400)
    }

    private fun stopCapture() {
        handler?.removeCallbacks(heartbeat)
        virtualDisplay?.release()
        virtualDisplay = null
        imageReader?.close()
        imageReader = null
        projection?.stop()
        projection = null
        SessionManager.listener?.onLog("capture stopped")
        stopSelf()
    }

    override fun onDestroy() {
        instance = null
        stopCapture()
        thread?.quitSafely()
        thread = null
        super.onDestroy()
    }

    companion object {
        private const val MAX_FRAME_W = 1280
        private const val JPEG_QUALITY = 72

        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"

        @Volatile
        var instance: ScreenCaptureService? = null
            private set

        fun start(context: Context, resultCode: Int, data: android.content.Intent) {
            val intent = Intent(context, ScreenCaptureService::class.java)
                .putExtra(EXTRA_RESULT_CODE, resultCode)
                .putExtra(EXTRA_RESULT_DATA, data)
            if (Build.VERSION.SDK_INT >= 26) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, ScreenCaptureService::class.java))
        }
    }
}
