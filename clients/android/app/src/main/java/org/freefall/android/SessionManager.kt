package org.freefall.android

import android.os.Handler
import android.os.Looper
import org.json.JSONArray
import org.json.JSONObject

/**
 * The session state machine: `session.create` -> `session.created`, then the
 * brain's events on one side and the client's reports on the other.
 *
 * One clock ([clock]) stamps media headers, `captured` and CommandResult
 * `at`, which is what the brain's `client_to_session` offset needs.
 * Commands execute on a single background thread, in the order the brain
 * sends them (it waits for each result before the next line).
 */
object SessionManager {
    /** What the UI needs to show or answer. */
    interface Listener {
        fun onLog(line: String)
        fun onConnected(session: String)
        fun onDisconnected(reason: String)
        fun onConfirm(confirmId: String, summary: String, countdownS: Double)
        fun onSpeechFallback()
        fun onLabel(label: String)
        fun requestFrame()
    }

    var listener: Listener? = null

    val clock = SessionClock()
    val geometry = FrameGeometry()

    var mode: String = "dry-run"
    var driveConsent: Boolean = false

    @Volatile
    var session: String? = null
        private set

    private var connection: BrainConnection? = null
    private var executor: CommandExecutor? = null
    private var overlay: DrawOverlay? = null
    private val main = Handler(Looper.getMainLooper())
    private val execThread = java.util.concurrent.SingleThreadExecutor { r ->
        Thread(r, "freefall-exec").apply { isDaemon = true }
    }

    private var mediaSeq = 0
    private var lastFrameW = 0
    private var lastFrameH = 0

    /** Coalesce client.state sends: focus, app and pointer changes. */
    private val stateRunnable = Runnable { sendClientState() }
    private var stateDirty = true

    fun attachExecutor(executor: CommandExecutor, overlay: DrawOverlay) {
        this.executor = executor
        this.overlay = overlay
    }

    // ---- connect -------------------------------------------------------------

    fun connect(url: String) {
        disconnect("reconnecting")
        clock.restart()
        mediaSeq = 0
        connection = BrainConnection(
            onEnvelope = { env -> handleEnvelope(env) },
            onBinary = { bytes -> handleBinary(bytes) },
            onOpen = {
                listener?.onLog("socket open, creating session ($mode)")
                sendSessionCreate()
            },
            onClosed = { reason ->
                session = null
                listener?.onDisconnected(reason)
            },
        ).also { it.connect(url) }
    }

    fun disconnect(reason: String = "user disconnect") {
        overlay?.detach()
        connection?.close()
        connection = null
        session = null
        listener?.onDisconnected(reason)
    }

    val isConnected: Boolean get() = session != null

    private fun sendSessionCreate() {
        val data = JSONObject()
        data.put("mode", mode)
        data.put("modes", JSONArray(listOf("dry-run", "drive", "guide")))
        data.put("client", Protocol.CLIENT_NAME)
        data.put("platform", "android")
        // ax.query: the tree when the model asks; draw: the overlay.
        // No ax.elements: element tables need one bound target app, and the
        // phone's foreground app changes constantly.
        data.put("capabilities", JSONArray(listOf("ax.query", "draw")))
        data.put("input_backend", "accessibility")
        data.put("capture", "screen")
        val dm = android.content.res.Resources.getSystem().displayMetrics
        val displays = JSONArray()
        displays.put(
            JSONObject().apply {
                put("id", 1)
                put("width_pt", (geometry.screenW.takeIf { it > 0 } ?: dm.widthPixels) / geometry.density)
                put("height_pt", (geometry.screenH.takeIf { it > 0 } ?: dm.heightPixels) / geometry.density)
                put("scale", geometry.density)
                put("origin", JSONArray(listOf(0, 0)))
            },
        )
        data.put("displays", displays)
        data.put("confirmations", true)
        data.put("drive_consent", mode == "drive" && driveConsent)
        send("session.create", data)
    }

    // ---- brain -> client -----------------------------------------------------

    private fun handleEnvelope(env: JSONObject) {
        val type = env.optString("type")
        val data = env.optJSONObject("data") ?: JSONObject()
        when (type) {
            "session.created" -> {
                session = data.optString("session").ifEmpty { null }
                listener?.onConnected(session ?: "session")
                sendClientState()
                listener?.onLabel(data.optString("provider"))
            }
            "computer.commands" -> handleCommands(data)
            "confirm.request" -> {
                val id = data.optString("confirm_id")
                val summary = data.optString("summary")
                val cd = data.optDouble("countdown_s", 30.0)
                listener?.onConfirm(id, summary, cd)
            }
            "say" -> listener?.onLog("say: ${data.optString("text")}")
            "computer.label.updated" -> listener?.onLabel(data.optString("label"))
            "task.updated" ->
                listener?.onLog(
                    "task ${data.optInt("task_id")} ${data.optString("state")}: ${data.optString("title")}",
                )
            "error" -> {
                listener?.onLog("error ${data.optString("code")}: ${data.optString("message")}")
                if (data.optBoolean("speech_fallback")) listener?.onSpeechFallback()
            }
            "ax.query" -> handleAxQuery(data)
            // display-only or not advertised
            "clock.report", "live.state", "live.transcript", "ink.draw",
            "computer.safety.started", "computer.safety.finished" -> Unit
            else -> Unit // unknown: ignore, never crash the socket
        }
    }

    private fun handleCommands(data: JSONObject) {
        val cmds = data.optJSONArray("cmds") ?: return
        val exec = executor ?: return
        val currentMode = mode
        execThread.execute {
            val outcomes = ArrayList<CommandExecutor.Outcome>()
            for (i in 0 until cmds.length()) {
                val cmd = cmds.optJSONObject(i) ?: continue
                outcomes += exec.execute(cmd, currentMode)
            }
            main.post {
                val payload = outcomesToJson(outcomes) { clock.seconds() }
                send("computer.command.results", payload)
                // The model looks at the result of what it just did: push a
                // fresh frame so the next line is not judged on a stale one.
                listener?.requestFrame()
                pushClientStateSoon()
            }
        }
    }

    private fun handleAxQuery(data: JSONObject) {
        val queryId = data.optString("query_id")
        val a11y = FreefallAccessibilityService.instance
        val result = JSONObject()
        result.put("query_id", queryId)
        val elements = JSONArray()
        if (a11y != null && geometry.frameW > 0) {
            for (e in a11y.queryElements(geometry.frameW, geometry.frameH, geometry.screenW)) {
                elements.put(JSONObject(e))
            }
            result.put("app", a11y.frontmostLabel ?: JSONObject.NULL)
            result.put("frame", JSONArray(listOf(geometry.frameW, geometry.frameH)))
        }
        result.put("elements", elements)
        send("ax.result", result)
    }

    private fun handleBinary(bytes: ByteArray) {
        if (bytes.size < Protocol.HEADER_BYTES) return
        // kind 3 = brain voice (voice.out not advertised; ignore either way).
    }

    // ---- client -> brain -----------------------------------------------------

    fun send(type: String, data: JSONObject) {
        val ok = connection?.sendJson(Protocol.envelope(type, data, session, clock.seconds())) == true
        if (!ok && type != "session.create") {
            listener?.onLog("not connected ($type dropped)")
        }
    }

    /** One JPEG + its media.frame.meta with the same seq. */
    fun onFrame(jpeg: ByteArray, width: Int, height: Int, captured: Double) {
        if (session == null) return
        mediaSeq += 1
        lastFrameW = width
        lastFrameH = height
        geometry.updateFrame(width, height)
        val frame = Protocol.mediaFrame(Protocol.KIND_JPEG, clock.seconds(), mediaSeq, jpeg)
        connection?.sendBinary(frame)
        val meta = JSONObject()
        meta.put("seq", mediaSeq)
        meta.put("width", width)
        meta.put("height", height)
        meta.put("display", 1)
        meta.put("scale", geometry.density)
        meta.put("captured", captured)
        send("media.frame.meta", meta)
    }

    fun sendAudio(pcm: ByteArray) {
        if (session == null) return
        val frame = Protocol.mediaFrame(Protocol.KIND_AUDIO, clock.seconds(), 0, pcm)
        connection?.sendBinary(frame)
    }

    fun sendAudioEnd() {
        send("input.audio.end", JSONObject())
    }

    fun sendText(text: String, spoken: Boolean) {
        val data = JSONObject().put("text", text)
        if (spoken) data.put("spoken", true)
        send("input.text.append", data)
        listener?.onLog(if (spoken) "heard: $text" else "task: $text")
    }

    fun sendConfirm(confirmId: String, approved: Boolean) {
        val data = JSONObject()
        data.put("confirm_id", confirmId)
        data.put("approved", approved)
        send("confirm.reply", data)
    }

    /** Stop (Back pressed twice): escape stops the turn, frees held keys. */
    fun sendNackEscape() {
        val exec = executor
        val heldIds = exec?.heldCmdIds?.toList() ?: emptyList()
        val released = exec?.releaseAll() ?: emptyList()
        val data = JSONObject()
        data.put("scope", "escape")
        data.put("cmd_ids", JSONArray(heldIds))
        data.put("released", JSONArray(released))
        send("computer.input.nack", data)
        listener?.onLog("stopped (escape)")
    }

    // ---- client.state --------------------------------------------------------

    /** Mark state changed; coalesced send (focus changes can burst). */
    fun pushClientStateSoon() {
        stateDirty = true
        main.removeCallbacks(stateRunnable)
        main.postDelayed(stateRunnable, 300)
    }

    fun sendClientState() {
        if (session == null) return
        stateDirty = false
        val exec = executor
        val a11y = FreefallAccessibilityService.instance
        val data = JSONObject()
        data.put("held", JSONArray(exec?.heldSnapshot() ?: emptyList<String>()))
        // Pointer in display points (pt), what the brain's DisplayInfo uses.
        val px = exec?.pointerScreenX ?: 0f
        val py = exec?.pointerScreenY ?: 0f
        data.put(
            "pointer",
            JSONObject().apply {
                put("x", geometry.toPt(px))
                put("y", geometry.toPt(py))
            },
        )
        a11y?.frontmostLabel?.let { data.put("frontmost_app", it) }
        a11y?.frontmostPackage?.let { data.put("frontmost_bundle", it) }
        val role = a11y?.focusRole
        val focusTitle = a11y?.focusTitle
        if (role != null) {
            data.put(
                "ax_focus",
                JSONObject().apply {
                    put("role", role)
                    put("title", focusTitle ?: "")
                },
            )
        }
        data.put("drive_consent", mode == "drive" && driveConsent)
        send("client.state", data)
    }

    /** The accessibility service noticed a change. */
    fun onA11yStateChanged() = pushClientStateSoon()
}
