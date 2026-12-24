package org.freefall.android

import android.Manifest
import android.accessibilityservice.AccessibilityServiceInfo
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.view.View
import android.view.accessibility.AccessibilityManager
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import java.util.Locale

/**
 * The one screen of the app, in English by design (the voice, not the UI,
 * follows the user's language: the brain transcribes with its configured
 * `stt_language`, and the speech-fallback recognizer below defaults to
 * Hindi).
 *
 * Flow: connect -> grant screen capture -> enable the Freefall accessibility
 * service (and the keyboard for keys) -> hold to talk or type a task.
 */
class MainActivity : AppCompatActivity(), SessionManager.Listener,
    FreefallAccessibilityService.Listener {

    private lateinit var brainUrl: EditText
    private lateinit var modeSpinner: Spinner
    private lateinit var connectButton: Button
    private lateinit var captureButton: Button
    private lateinit var a11yButton: Button
    private lateinit var imeButton: Button
    private lateinit var driveConsent: CheckBox
    private lateinit var talkButton: Button
    private lateinit var stopButton: Button
    private lateinit var taskInput: EditText
    private lateinit var sendButton: Button
    private lateinit var speechLocale: Spinner
    private lateinit var statusLog: TextView
    private lateinit var statusScroll: ScrollView

    private val modes = listOf("dry-run", "drive", "guide")
    private val modeLabels = listOf("Dry run (nothing posted)", "Drive (controls the phone)", "Guide (points and draws)")

    private var mic: MicRecorder? = null
    private var speech: SpeechRecognizer? = null
    private var confirmInFlight: String? = null
    private var backArmedAt = 0L

    private val projectionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            if (result.resultCode == RESULT_OK && result.data != null) {
                ScreenCaptureService.start(this, result.resultCode, result.data!!)
                captureButton.text = getString(R.string.stop_capture)
            } else {
                log("screen capture denied")
            }
        }

    private val permissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { perms ->
            if (perms[Manifest.permission.RECORD_AUDIO] != true) {
                log("microphone permission denied: voice is off")
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        brainUrl = findViewById(R.id.brainUrl)
        modeSpinner = findViewById(R.id.modeSpinner)
        connectButton = findViewById(R.id.connectButton)
        captureButton = findViewById(R.id.captureButton)
        a11yButton = findViewById(R.id.a11yButton)
        imeButton = findViewById(R.id.imeButton)
        driveConsent = findViewById(R.id.driveConsent)
        talkButton = findViewById(R.id.talkButton)
        stopButton = findViewById(R.id.stopButton)
        taskInput = findViewById(R.id.taskInput)
        sendButton = findViewById(R.id.sendButton)
        speechLocale = findViewById(R.id.speechLocale)
        statusLog = findViewById(R.id.statusLog)
        statusScroll = findViewById(R.id.statusScroll)

        modeSpinner.adapter = ArrayAdapter(this, android.R.layout.simple_spinner_dropdown_item, modeLabels)
        speechLocale.adapter = ArrayAdapter(
            this,
            android.R.layout.simple_spinner_dropdown_item,
            listOf("Hindi (hi-IN)", "English (en-US)", "Auto (hi-IN)"),
        )
        // A phone's own clock: the brain must be reachable on the LAN.
        brainUrl.setText("ws://10.0.2.2:8765/v1/session")

        SessionManager.listener = this
        FreefallAccessibilityService.instance?.listener = this

        val geometry = SessionManager.geometry
        val dm = resources.displayMetrics
        geometry.updateScreen(dm.widthPixels, dm.heightPixels, dm.density)
        // One overlay shared by the executor (draw lines) and the session
        // (detach on disconnect).
        val overlay = DrawOverlay(this, geometry)
        val executor = CommandExecutor(
            this,
            geometry,
            overlay,
            a11y = { FreefallAccessibilityService.instance },
            ime = { FreefallIme.instance },
        )
        SessionManager.attachExecutor(executor, overlay)

        connectButton.setOnClickListener {
            if (SessionManager.isConnected) {
                SessionManager.disconnect()
            } else {
                val selected = modes[modeSpinner.selectedItemPosition]
                // The brain refuses session.create without consent on Drive.
                if (selected == "drive" && !driveConsent.isChecked) {
                    toast("Tick the Drive consent checkbox first")
                    return@setOnClickListener
                }
                requestPermissions()
                SessionManager.mode = selected
                SessionManager.driveConsent = driveConsent.isChecked
                SessionManager.connect(brainUrl.text.toString().trim())
            }
        }

        modeSpinner.onItemSelectedListener = object : android.widget.AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: android.widget.AdapterView<*>?, view: View?, position: Int, id: Long) {
                SessionManager.mode = modes[position]
                driveConsent.visibility = if (modes[position] == "drive") View.VISIBLE else View.GONE
            }

            override fun onNothingSelected(parent: android.widget.AdapterView<*>?) = Unit
        }

        captureButton.setOnClickListener {
            if (ScreenCaptureService.instance != null) {
                ScreenCaptureService.stop(this)
                captureButton.text = getString(R.string.start_capture)
            } else {
                val mpm = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                projectionLauncher.launch(mpm.createScreenCaptureIntent())
            }
        }

        a11yButton.setOnClickListener {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }
        imeButton.setOnClickListener {
            startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
        }

        driveConsent.setOnCheckedChangeListener { _, checked ->
            SessionManager.driveConsent = checked
            SessionManager.sendClientState()
        }

        talkButton.setOnTouchListener { _, event ->
            when (event.action) {
                android.view.MotionEvent.ACTION_DOWN -> startTalking()
                android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> stopTalking()
            }
            true
        }

        stopButton.setOnClickListener { SessionManager.sendNackEscape() }

        sendButton.setOnClickListener {
            val text = taskInput.text.toString().trim()
            if (text.isEmpty()) return@setOnClickListener
            SessionManager.sendText(text, spoken = false)
            taskInput.text.clear()
        }

        refreshStatusDots()
    }

    override fun onResume() {
        super.onResume()
        FreefallAccessibilityService.instance?.listener = this
        refreshStatusDots()
    }

    override fun onPause() {
        FreefallAccessibilityService.instance?.let { if (it.listener === this) it.listener = null }
        super.onPause()
    }

    private fun requestPermissions() {
        val need = ArrayList<String>()
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO)
            != PackageManager.PERMISSION_GRANTED
        ) {
            need += Manifest.permission.RECORD_AUDIO
        }
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED
        ) {
            need += Manifest.permission.POST_NOTIFICATIONS
        }
        if (need.isNotEmpty()) permissionLauncher.launch(need.toTypedArray())
    }

    private fun refreshStatusDots() {
        val am = getSystemService(ACCESSIBILITY_SERVICE) as AccessibilityManager
        val a11yOn = am.getEnabledAccessibilityServiceList(AccessibilityServiceInfo.FEEDBACK_ALL_MASK)
            .any { it.resolveInfo.serviceInfo.packageName == packageName }
        a11yButton.alpha = if (a11yOn) 1f else 0.55f
        imeButton.alpha = if (FreefallIme.isOurImeEnabled(this)) 1f else 0.55f
        captureButton.alpha = if (ScreenCaptureService.instance != null) 1f else 0.55f
    }

    // ---- push to talk --------------------------------------------------------

    private fun startTalking() {
        if (!SessionManager.isConnected) {
            toast("Connect to the brain first")
            return
        }
        val recorder = MicRecorder { chunk -> SessionManager.sendAudio(chunk) }
        mic = recorder
        val err = recorder.start()
        if (err != null) {
            toast(err)
            mic = null
            return
        }
        talkButton.alpha = 0.6f
    }

    private fun stopTalking() {
        talkButton.alpha = 1f
        val recorder = mic ?: return
        mic = null
        if (recorder.stop()) {
            SessionManager.sendAudioEnd()
        }
    }

    // ---- on-device speech fallback ------------------------------------------

    override fun onSpeechFallback() {
        // The brain's STT could not transcribe: recognize on the phone and
        // send the text as spoken (input.text.append with spoken: true).
        toast("On-device recognition…")
        val locale = when (speechLocale.selectedItemPosition) {
            1 -> Locale.US
            else -> Locale("hi", "IN")
        }
        if (!SpeechRecognizer.isRecognitionAvailable(this)) {
            log("speech fallback: no recognizer on this device")
            return
        }
        speech?.destroy()
        speech = SpeechRecognizer.createSpeechRecognizer(this).apply {
            setRecognitionListener(object : RecognitionListener {
                override fun onResults(results: Bundle?) {
                    val text = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                        ?.firstOrNull()?.trim()
                    if (!text.isNullOrEmpty()) SessionManager.sendText(text, spoken = true)
                }

                override fun onError(error: Int) {
                    log("speech fallback failed ($error)")
                }

                override fun onReadyForSpeech(params: Bundle?) = Unit
                override fun onBeginningOfSpeech() = Unit
                override fun onRmsChanged(rmsdB: Float) = Unit
                override fun onBufferReceived(buffer: ByteArray?) = Unit
                override fun onEndOfSpeech() = Unit
                override fun onPartialResults(partialResults: Bundle?) = Unit
                override fun onEvent(eventType: Int, params: Bundle?) = Unit
            })
            startListening(
                Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
                    putExtra(
                        RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                        RecognizerIntent.LANGUAGE_MODEL_FREE_FORM,
                    )
                    putExtra(RecognizerIntent.EXTRA_LANGUAGE, locale.toLanguageTag())
                },
            )
        }
    }

    // ---- SessionManager.Listener --------------------------------------------

    override fun onLog(line: String) = log(line)

    override fun onConnected(session: String) {
        log("session $session")
        connectButton.text = getString(R.string.disconnect)
        captureButton.alpha = 1f
        refreshStatusDots()
        if (ScreenCaptureService.instance == null) {
            log("grant screen capture so the brain can see the phone")
        }
    }

    override fun onDisconnected(reason: String) {
        log("disconnected: $reason")
        connectButton.text = getString(R.string.connect)
        refreshStatusDots()
    }

    override fun onConfirm(confirmId: String, summary: String, countdownS: Double) {
        if (confirmInFlight != null) {
            SessionManager.sendConfirm(confirmId, false)
            return
        }
        confirmInFlight = confirmId
        var answered = false
        val dialog = AlertDialog.Builder(this)
            .setTitle("Freefall asks")
            .setMessage(summary)
            .setPositiveButton("Approve") { _, _ ->
                answered = true
                confirmInFlight = null
                SessionManager.sendConfirm(confirmId, true)
            }
            .setNegativeButton("Deny") { _, _ ->
                answered = true
                confirmInFlight = null
                SessionManager.sendConfirm(confirmId, false)
            }
            .setOnCancelListener {
                confirmInFlight = null
                SessionManager.sendConfirm(confirmId, false)
            }
            .create()
        dialog.show()
        // The brain's own countdown: deny when it runs out.
        dialog.window?.decorView?.postDelayed({
            if (!answered && confirmInFlight == confirmId) {
                answered = true
                confirmInFlight = null
                SessionManager.sendConfirm(confirmId, false)
                dialog.dismiss()
            }
        }, (countdownS * 1000).toLong())
    }

    override fun onLabel(label: String) {
        // The brain's status line: keep it visible at the top of the log.
        if (label.isNotEmpty()) log("status: $label")
    }

    override fun requestFrame() {
        ScreenCaptureService.instance?.sendFrame()
    }

    // ---- FreefallAccessibilityService.Listener -------------------------------

    override fun onFrontmostApp(pkg: String?, label: String?) {
        SessionManager.onA11yStateChanged()
    }

    override fun onFocusChanged(role: String?, title: String?) {
        SessionManager.onA11yStateChanged()
    }

    // ---- back = stop ---------------------------------------------------------

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        val now = android.os.SystemClock.elapsedRealtime()
        if (SessionManager.isConnected && now - backArmedAt < 1500) {
            SessionManager.sendNackEscape()
            backArmedAt = 0
            return
        }
        if (SessionManager.isConnected) {
            backArmedAt = now
            toast("Press Back again to stop Freefall")
            return
        }
        @Suppress("DEPRECATION")
        super.onBackPressed()
    }

    // ---- helpers -------------------------------------------------------------

    private fun log(line: String) {
        statusLog.append("\n$line")
        statusScroll.post { statusScroll.fullScroll(View.FOCUS_DOWN) }
    }

    private fun toast(msg: String) = Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()
}
