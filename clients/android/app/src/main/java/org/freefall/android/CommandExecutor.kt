package org.freefall.android

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.BitmapFactory
import android.os.SystemClock
import android.util.Base64
import android.view.KeyEvent
import org.json.JSONArray
import org.json.JSONObject

/**
 * Runs one `computer.commands` line and reports it the way the brain reads
 * a reply: `computer.command.results` with `{cmd_id, ok, at, error?,
 * observed:{via, planned?}}` — `at` on the session clock, `via` from the
 * protocol's x-observed-via list.
 *
 * Modes, mirroring the macOS executor:
 * - dry-run: mutating lines post nothing, acknowledged with via "dry-run"
 *   and the planned line;
 * - guide: mutating lines are refused with the protocol's guide refusal;
 * - drive/background: real gestures, keys and text (background behaves like
 *   drive on Android: there is one screen, no separate window to stay inside);
 * - draw lines render on the overlay in every mode and ack with "overlay".
 */
class CommandExecutor(
    private val context: Context,
    private val geometry: FrameGeometry,
    private val overlay: DrawOverlay,
    private val a11y: () -> FreefallAccessibilityService?,
    private val ime: () -> FreefallIme?,
) {
    companion object {
        const val GUIDE_REFUSAL = "guide_mode: Guide never acts; point, circle or say instead"

        /** Verbs that post real input (gate's MUTATING set). */
        val MUTATING = setOf(
            "click", "double", "drag", "type", "press", "hold", "scroll",
            "open", "copy", "el_press", "el_type", "el_focus", "focus",
        )

        /** Draw verbs never post input; they acknowledge with overlay. */
        val DRAW_VERBS = setOf(
            "box", "highlight", "circle", "ellipse", "line", "arrow", "stroke",
            "pen", "marker", "step", "label", "card", "answer", "point",
            "clear", "erase",
        )
    }

    data class Outcome(
        val cmdId: String,
        val ok: Boolean,
        val error: String? = null,
        val via: String = "noop",
        val planned: List<String>? = null,
    )

    /** Modifiers held by `hold`/`release`, applied to later key events. */
    private val heldModifiers = LinkedHashSet<String>()

    /** Last touch in screen px, reported in client.state (points). */
    @Volatile
    var pointerScreenX = 0f

    @Volatile
    var pointerScreenY = 0f

    /** cmd ids whose input is currently held, for computer.input.nack. */
    val heldCmdIds = ArrayList<String>()

    /** The modifiers currently held by `hold`, as the protocol names them. */
    fun heldSnapshot(): List<String> = heldModifiers.toList()

    /** Give up every held modifier (escape / stop) and report what was held. */
    fun releaseAll(): List<String> {
        val was = heldModifiers.toList()
        heldModifiers.clear()
        heldCmdIds.clear()
        pendingStroke = null
        return was
    }

    /** For `hold mouse left`: the stroke accumulates until `release mouse`. */
    private var pendingStroke: MutableList<Pair<Float, Float>>? = null
    private var pendingStrokeButton = "left"

    fun execute(cmd: JSONObject, mode: String): Outcome {
        val cmdId = cmd.optString("cmd_id")
        val line = cmd.optString("line")
        val tokens = tokenizeLine(line)
        if (tokens.isNullOrEmpty()) {
            return Outcome(cmdId, false, "bad_command: empty line")
        }
        val verb = tokens[0]

        // Element tables (#N) need one bound target app; the phone session
        // never has one, so the brain never lists elements — refuse politely
        // if a line with a table arrives anyway.
        if (cmd.has("element")) return bad(cmdId, "no_target_app")

        // The overlay draws in every mode, including dry-run and guide.
        if (verb in DRAW_VERBS) {
            val err = overlay.render(line)
            return if (err == null) Outcome(cmdId, true, via = "overlay")
            else Outcome(cmdId, false, err)
        }

        if (verb in MUTATING) {
            when (mode) {
                "dry-run" ->
                    return Outcome(cmdId, true, via = "dry-run", planned = listOf(line))
                "guide" -> return Outcome(cmdId, false, GUIDE_REFUSAL)
            }
        }

        // Non-posting lines the brain already handled itself: ack, no input.
        when (verb) {
            "say", "note", "done", "task", "inspect" ->
                return Outcome(cmdId, true, via = "noop")
        }

        return try {
            when (verb) {
                "move" -> {
                    val (x, y) = args2(tokens) ?: return bad(cmdId, "bad_command: move X Y")
                    pointerScreenX = geometry.toScreenX(x)
                    pointerScreenY = geometry.toScreenY(y)
                    // While `hold mouse left` is down, moves extend its stroke.
                    pendingStroke?.add(pointerScreenX to pointerScreenY)
                    Outcome(cmdId, true, via = if (mode == "dry-run") "dry-run" else "noop")
                }
                "click" -> click(cmdId, tokens, mode)
                "double" -> {
                    val (x, y) = args2(tokens) ?: return bad(cmdId, "bad_command: double X Y")
                    val ok = a11y()?.doubleTap(geometry.toScreenX(x), geometry.toScreenY(y)) ?: false
                    if (ok) touched(cmdId, x, y) else bad(cmdId, "the accessibility service is off")
                }
                "drag" -> {
                    if (tokens.size < 5) return bad(cmdId, "bad_command: drag X1 Y1 X2 Y2")
                    val n = nums(tokens, 1, 4) ?: return bad(cmdId, "bad_command: drag X1 Y1 X2 Y2")
                    val ok = a11y()?.drag(
                        geometry.toScreenX(n[0]), geometry.toScreenY(n[1]),
                        geometry.toScreenX(n[2]), geometry.toScreenY(n[3]),
                    ) ?: false
                    if (ok) touched(cmdId, n[2], n[3]) else bad(cmdId, "the accessibility service is off")
                }
                "scroll" -> {
                    if (tokens.size < 5) return bad(cmdId, "bad_command: scroll X Y DX DY")
                    val n = nums(tokens, 1, 4) ?: return bad(cmdId, "bad_command: scroll X Y DX DY")
                    // DY > 0 scrolls the content down: the finger swipes up
                    // (negative Y), same for DX.
                    val ok = a11y()?.swipe(
                        geometry.toScreenX(n[0]), geometry.toScreenY(n[1]),
                        -n[2], -n[3],
                    ) ?: false
                    if (ok) touched(cmdId, n[0], n[1]) else bad(cmdId, "the accessibility service is off")
                }
                "type" -> typeText(cmdId, tokens)
                "press" -> press(cmdId, tokens)
                "hold" -> hold(tokens, cmdId)
                "release" -> release(tokens, cmdId)
                "wait" -> {
                    val ms = tokens.getOrNull(1)?.toLongOrNull()
                        ?: return bad(cmdId, "bad_command: wait MS")
                    if (mode != "dry-run") SystemClock.sleep(ms.coerceAtMost(10_000))
                    Outcome(cmdId, true, via = "noop")
                }
                "open" -> bad(cmdId, "bad_command: open is not available on Android; tap the app instead")
                "copy" -> copy(cmdId, cmd)
                "focus" -> {
                    // focus #N without a table cannot arrive (no ax.elements
                    // capability); a coordinate focus is not in the grammar.
                    bad(cmdId, "no_target_app")
                }
                else -> bad(cmdId, "bad_command: unknown line")
            }
        } catch (e: Exception) {
            bad(cmdId, "bad_command: ${e.message ?: e.javaClass.simpleName}")
        }
    }

    private fun bad(cmdId: String, error: String) = Outcome(cmdId, false, error)

    private fun touched(cmdId: String, frameX: Float, frameY: Float): Outcome {
        pointerScreenX = geometry.toScreenX(frameX)
        pointerScreenY = geometry.toScreenY(frameY)
        return Outcome(cmdId, true, via = "hid-events")
    }

    // ---- pointer buttons -----------------------------------------------------

    private fun click(cmdId: String, tokens: List<String>, mode: String): Outcome {
        if (tokens.size < 3) return bad(cmdId, "bad_command: click X Y [left|right|middle] [xN]")
        val n = nums(tokens, 1, 2) ?: return bad(cmdId, "bad_command: click X Y ...")
        var button = "left"
        var times = 1
        for (t in tokens.drop(3)) {
            when (t) {
                "left", "right", "middle" -> button = t
                else -> if (t.startsWith("x") && t.drop(1).toIntOrNull() != null) {
                    times = t.drop(1).toInt().coerceIn(1, 5)
                }
            }
        }
        if (button == "middle") return bad(cmdId, "bad_command: no middle button on Android")
        val x = geometry.toScreenX(n[0])
        val y = geometry.toScreenY(n[1])
        val svc = a11y() ?: return bad(cmdId, "the accessibility service is off")
        val ok = when {
            button == "right" -> svc.longPress(x, y)
            times >= 2 -> {
                svc.doubleTap(x, y)
                true
            }
            else -> svc.tap(x, y)
        }
        return if (ok) touched(cmdId, n[0], n[1]) else bad(cmdId, "the gesture was cancelled")
    }

    // ---- text ----------------------------------------------------------------

    private fun typeText(cmdId: String, tokens: List<String>): Outcome {
        val text = tokens.getOrNull(1) ?: return bad(cmdId, "bad_command: type \"text\"")
        if (text.isEmpty()) return Outcome(cmdId, true, via = "noop")
        val svc = a11y()
        if (svc != null) {
            val err = svc.typeText(text)
            if (err.isEmpty()) return Outcome(cmdId, true, via = "ax-insert")
            // Nothing focused: the keyboard cannot help either; tell the model
            // what it must do first (click the field).
            if (err == "no focused text field") return bad(cmdId, "bad_command: $err (click it first)")
        }
        // Fallback: the Freefall keyboard commits the text directly.
        val kbd = ime()
        if (kbd != null && FreefallIme.isOurImeEnabled(context)) {
            val parts = text.split('\n')
            for ((i, part) in parts.withIndex()) {
                if (part.isNotEmpty() && !kbd.commit(part)) {
                    return bad(cmdId, "bad_command: the keyboard is not accepting text")
                }
                if (i < parts.lastIndex && !kbd.sendKey(KeyEvent.KEYCODE_ENTER, 0)) {
                    return bad(cmdId, "bad_command: could not send return")
                }
            }
            return Outcome(cmdId, true, via = "hid-events")
        }
        return bad(cmdId, "bad_command: no focused text field (click it first)")
    }

    // ---- keys ----------------------------------------------------------------

    private fun press(cmdId: String, tokens: List<String>): Outcome {
        val combo = tokens.getOrNull(1) ?: return bad(cmdId, "bad_command: press KEY[+KEY]")
        val keys = combo.split('+').map { it.trim().lowercase() }.filter { it.isNotEmpty() }
        if (keys.isEmpty()) return bad(cmdId, "bad_command: press KEY[+KEY]")
        if (keys.any { it in setOf("cmd", "win", "super", "globe", "fn") }) {
            return bad(cmdId, "bad_command: this phone has no cmd or win key")
        }
        // Escape and Home are global actions; they need no keyboard.
        if (keys.size == 1 && keys[0] in setOf("escape", "home", "appswitch")) {
            val svc = a11y() ?: return bad(cmdId, "the accessibility service is off")
            val err = svc.globalAction(keys[0])
            return if (err == null) Outcome(cmdId, true, via = "hid-events") else bad(cmdId, err)
        }
        val kbd = ime() ?: return bad(cmdId, "bad_command: enable the Freefall keyboard first")
        if (!FreefallIme.isOurImeEnabled(context)) {
            return bad(cmdId, "bad_command: enable the Freefall keyboard (Settings > System > Keyboard)")
        }
        val main = keys.last()
        val code = keyCode(main) ?: return bad(cmdId, "bad_command: unknown key $main")
        val meta = metaState(keys.dropLast(1) + heldModifiers)
        if (code == KeyEvent.KEYCODE_UNKNOWN) return bad(cmdId, "bad_command: unknown key $main")
        val ok = kbd.sendKey(code, meta)
        return if (ok) Outcome(cmdId, true, via = "hid-events") else bad(cmdId, "the key was not accepted")
    }

    private fun hold(tokens: List<String>, cmdId: String): Outcome {
        val key = tokens.getOrNull(1)?.lowercase() ?: return bad(cmdId, "bad_command: hold KEY")
        if (key == "mouse") return holdMouse(tokens, cmdId, holding = true)
        if (key !in MODIFIERS) return bad(cmdId, "bad_command: hold is for modifiers only")
        if (key in setOf("cmd", "win", "super")) return bad(cmdId, "bad_command: this phone has no cmd key")
        heldModifiers += key
        heldCmdIds += cmdId
        return Outcome(cmdId, true, via = "noop")
    }

    private fun release(tokens: List<String>, cmdId: String): Outcome {
        val key = tokens.getOrNull(1)?.lowercase() ?: return bad(cmdId, "bad_command: release KEY")
        if (key == "mouse") return holdMouse(tokens, cmdId, holding = false)
        heldModifiers -= key
        heldCmdIds.remove(cmdId)
        return Outcome(cmdId, true, via = "noop")
    }

    /** `hold mouse [btn]` starts a stroke at the pointer; `release mouse` sends it. */
    private fun holdMouse(tokens: List<String>, cmdId: String, holding: Boolean): Outcome {
        return if (holding) {
            val button = tokens.getOrNull(2) ?: "left"
            if (button == "middle") return bad(cmdId, "bad_command: no middle button on Android")
            pendingStroke = mutableListOf(pointerScreenX to pointerScreenY)
            pendingStrokeButton = button
            Outcome(cmdId, true, via = "hid-events")
        } else {
            val stroke = pendingStroke
            pendingStroke = null
            if (stroke == null || stroke.size < 2) {
                // A press and release at one spot: tap / long press.
                val svc = a11y() ?: return bad(cmdId, "the accessibility service is off")
                val ok = if (pendingStrokeButton == "right") {
                    svc.longPress(pointerScreenX, pointerScreenY)
                } else {
                    svc.tap(pointerScreenX, pointerScreenY)
                }
                return if (ok) Outcome(cmdId, true, via = "hid-events") else bad(cmdId, "the gesture was cancelled")
            }
            val first = stroke.first()
            val last = stroke.last()
            val ok = a11y()?.drag(first.first, first.second, last.first, last.second) ?: false
            if (ok) Outcome(cmdId, true, via = "hid-events") else bad(cmdId, "the gesture was cancelled")
        }
    }

    // ---- copy ----------------------------------------------------------------

    private fun copy(cmdId: String, cmd: JSONObject): Outcome {
        val b64 = cmd.optString("image")
        if (b64.isEmpty()) return bad(cmdId, "bad_command: nothing to copy in that region")
        return try {
            val bytes = Base64.decode(b64, Base64.DEFAULT)
            val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
                ?: return bad(cmdId, "bad_command: nothing to copy in that region")
            val dir = java.io.File(context.cacheDir, "clipboard").apply { mkdirs() }
            val file = java.io.File(dir, "copy-${SystemClock.uptimeMillis()}.png")
            file.outputStream().use { bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, it) }
            val uri = androidx.core.content.FileProvider.getUriForFile(
                context, "${context.packageName}.fileprovider", file,
            )
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newUri(context.contentResolver, "Freefall picture", uri))
            Outcome(cmdId, true, via = "noop")
        } catch (e: Exception) {
            bad(cmdId, "bad_command: clipboard failed (${e.message ?: "error"})")
        }
    }

    // ---- helpers -------------------------------------------------------------

    private fun args2(tokens: List<String>): Pair<Float, Float>? {
        val n = nums(tokens, 1, 2) ?: return null
        return n[0] to n[1]
    }

    private fun nums(tokens: List<String>, from: Int, count: Int): FloatArray? {
        if (tokens.size < from + count) return null
        val out = FloatArray(count)
        for (i in 0 until count) {
            val v = tokens[from + i].toFloatOrNull() ?: return null
            out[i] = v
        }
        return out
    }

    private fun metaState(keys: Collection<String>): Int {
        var m = 0
        for (k in keys) {
            m |= when (k) {
                "control", "ctrl" -> KeyEvent.META_CTRL_ON
                "shift" -> KeyEvent.META_SHIFT_ON
                "option", "alt" -> KeyEvent.META_ALT_ON
                else -> 0
            }
        }
        return m
    }

    /** Protocol key names (Quartz-style, as the brain normalizes them) -> Android. */
    private fun keyCode(name: String): Int? = when (name) {
        "return", "enter" -> KeyEvent.KEYCODE_ENTER
        "tab" -> KeyEvent.KEYCODE_TAB
        "space" -> KeyEvent.KEYCODE_SPACE
        // The brain normalizes the wire name: "delete" is the backspace key,
        // "forwarddelete" the forward one (act/keys.py).
        "delete", "backspace" -> KeyEvent.KEYCODE_DEL
        "forwarddelete" -> KeyEvent.KEYCODE_FORWARD_DEL
        "left" -> KeyEvent.KEYCODE_DPAD_LEFT
        "right" -> KeyEvent.KEYCODE_DPAD_RIGHT
        "up" -> KeyEvent.KEYCODE_DPAD_UP
        "down" -> KeyEvent.KEYCODE_DPAD_DOWN
        "end" -> KeyEvent.KEYCODE_MOVE_END
        "pageup" -> KeyEvent.KEYCODE_PAGE_UP
        "pagedown" -> KeyEvent.KEYCODE_PAGE_DOWN
        "capslock" -> KeyEvent.KEYCODE_CAPS_LOCK
        "escape" -> KeyEvent.KEYCODE_ESCAPE
        "home" -> KeyEvent.KEYCODE_HOME
        in F_KEYS -> KeyEvent.KEYCODE_F1 + F_KEYS.indexOf(name)
        else -> when {
            name.length == 1 && name[0] in 'a'..'z' -> KeyEvent.KEYCODE_A + (name[0] - 'a')
            name.length == 1 && name[0] in '0'..'9' -> KeyEvent.KEYCODE_0 + (name[0] - '0')
            else -> when (name) {
                "=" -> KeyEvent.KEYCODE_EQUALS
                "+" -> KeyEvent.KEYCODE_EQUALS
                "-" -> KeyEvent.KEYCODE_MINUS
                "[" -> KeyEvent.KEYCODE_LEFT_BRACKET
                "]" -> KeyEvent.KEYCODE_RIGHT_BRACKET
                "'" -> KeyEvent.KEYCODE_APOSTROPHE
                ";" -> KeyEvent.KEYCODE_SEMICOLON
                "\\" -> KeyEvent.KEYCODE_BACKSLASH
                "," -> KeyEvent.KEYCODE_COMMA
                "/" -> KeyEvent.KEYCODE_SLASH
                "." -> KeyEvent.KEYCODE_PERIOD
                "`" -> KeyEvent.KEYCODE_GRAVE
                else -> null
            }
        }
    }

    private val MODIFIERS = setOf("control", "ctrl", "shift", "option", "alt", "cmd", "win", "super")
    private val F_KEYS = listOf(
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    )
}

/** Build the `results` payload the brain resolves a command from. */
fun outcomesToJson(outcomes: List<CommandExecutor.Outcome>, now: () -> Double): JSONObject {
    val results = JSONArray()
    for (o in outcomes) {
        val r = JSONObject()
        r.put("cmd_id", o.cmdId)
        r.put("ok", o.ok)
        r.put("at", now())
        if (o.error != null) r.put("error", o.error)
        val observed = JSONObject()
        observed.put("via", o.via)
        if (o.planned != null) {
            val planned = JSONArray()
            for (p in o.planned) planned.put(p)
            observed.put("planned", planned)
        }
        r.put("observed", observed)
        results.put(r)
    }
    val data = JSONObject()
    data.put("results", results)
    return data
}
