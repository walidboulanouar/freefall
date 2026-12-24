package org.freefall.android

import android.os.Handler
import android.os.Looper
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * One WebSocket to the brain (`ws://<host>:8765/v1/session`), mirroring the
 * macOS client's BrainConnection: JSON strings in, JSON strings and binary
 * media out. Callbacks arrive on the main thread.
 */
class BrainConnection(
    private val onEnvelope: (JSONObject) -> Unit,
    private val onBinary: (ByteArray) -> Unit,
    private val onOpen: () -> Unit,
    private val onClosed: (String) -> Unit,
) {
    private val client = OkHttpClient.Builder()
        .pingInterval(20, TimeUnit.SECONDS)
        .readTimeout(0, TimeUnit.MILLISECONDS) // long-lived socket
        .build()

    private val main = Handler(Looper.getMainLooper())
    private var ws: WebSocket? = null

    val isOpen: Boolean get() = ws != null

    fun connect(url: String) {
        val request = Request.Builder().url(url).build()
        ws = client.newWebSocket(
            request,
            object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    main.post { onOpen() }
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    try {
                        val env = JSONObject(text)
                        main.post { onEnvelope(env) }
                    } catch (_: Exception) {
                        // A malformed frame from the brain is not fatal; the
                        // next one is still worth reading.
                    }
                }

                override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
                    val data = bytes.toByteArray()
                    main.post { onBinary(data) }
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(1000, null)
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    main.post {
                        ws = null
                        onClosed(reason.ifEmpty { "closed ($code)" })
                    }
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    main.post {
                        ws = null
                        onClosed(t.message ?: t.javaClass.simpleName)
                    }
                }
            },
        )
    }

    fun sendJson(envelope: String): Boolean = ws?.send(envelope) ?: false

    fun sendBinary(frame: ByteArray): Boolean = ws?.send(ByteString.of(*frame)) ?: false

    fun close() {
        ws?.close(1000, "bye")
        ws = null
    }
}
