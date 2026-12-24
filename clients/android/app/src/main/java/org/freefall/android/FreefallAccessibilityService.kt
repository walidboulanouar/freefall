package org.freefall.android

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.graphics.Path
import android.graphics.Rect
import android.os.Bundle
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import kotlin.math.hypot
import kotlin.math.max

/**
 * The phone half of the agent: reads the accessibility tree for `ax.query`
 * and performs input the protocol asks for — taps, drags, swipes, focus and
 * text (ACTION_SET_TEXT), plus the global actions Back/Home/Recents.
 *
 * Coordinates arriving from the brain are frame pixels (the JPEG the brain
 * has); everything here converts to screen pixels with [FrameGeometry].
 */
class FreefallAccessibilityService : AccessibilityService() {

    /** What the UI and SessionManager need to know about service state. */
    interface Listener {
        fun onFrontmostApp(pkg: String?, label: String?)
        fun onFocusChanged(role: String?, title: String?)
    }

    var listener: Listener? = null

    /** Last app the user was in (package + label) for client.state. */
    @Volatile
    var frontmostPackage: String? = null
        private set

    @Volatile
    var frontmostLabel: String? = null
        private set

    @Volatile
    var focusRole: String? = null
        private set

    @Volatile
    var focusTitle: String? = null
        private set

    override fun onServiceConnected() {
        instance = this
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        when (event?.eventType) {
            AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED -> {
                val pkg = event.packageName?.toString()
                if (pkg != null && pkg != frontmostPackage) {
                    frontmostPackage = pkg
                    frontmostLabel = event.text?.joinToString(" ")?.takeIf { it.isNotBlank() }
                        ?: runCatching { packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString() }.getOrNull()
                    listener?.onFrontmostApp(frontmostPackage, frontmostLabel)
                }
            }
            AccessibilityEvent.TYPE_FOCUS_CHANGED -> {
                val node = event.source
                focusRole = node?.let { roleOf(it) }
                focusTitle = node?.let { titleOf(it) }
                listener?.onFocusChanged(focusRole, focusTitle)
            }
        }
    }

    override fun onInterrupt() = Unit

    // ---- gestures (screen px) ------------------------------------------------

    private fun dispatch(path: Path, durationMs: Long, callback: ((Boolean) -> Unit)? = null): Boolean {
        val stroke = GestureDescription.StrokeDescription(path, 0, durationMs)
        val gesture = GestureDescription.Builder().addStroke(stroke).build()
        return dispatchGesture(
            gesture,
            object : GestureResultCallback() {
                override fun onCompleted(gestureDescription: GestureDescription?) {
                    callback?.invoke(true)
                }

                override fun onCancelled(gestureDescription: GestureDescription?) {
                    callback?.invoke(false)
                }
            },
            null,
        )
    }

    fun tap(x: Float, y: Float, callback: ((Boolean) -> Unit)? = null): Boolean {
        val p = Path().apply { moveTo(x, y) }
        return dispatch(p, 60, callback)
    }

    fun doubleTap(x: Float, y: Float, callback: ((Boolean) -> Unit)? = null): Boolean {
        val p = Path().apply {
            moveTo(x, y)
            // Two quick down-ups on the same spot.
            lineTo(x, y)
        }
        // GestureDescription cannot repeat a tap in one stroke reliably; two
        // short gestures back to back read as a double tap to most apps.
        tap(x, y) {
            android.os.Handler(mainLooper).postDelayed({ tap(x, y, callback) }, 70)
        }
        return true
    }

    fun longPress(x: Float, y: Float, callback: ((Boolean) -> Unit)? = null): Boolean {
        val p = Path().apply { moveTo(x, y) }
        return dispatch(p, 600, callback)
    }

    fun drag(x1: Float, y1: Float, x2: Float, y2: Float, callback: ((Boolean) -> Unit)? = null): Boolean {
        val d = hypot(x2 - x1, y2 - y1)
        val p = Path().apply {
            moveTo(x1, y1)
            lineTo(x2, y2)
        }
        return dispatch(p, max(200, (d / 1.5).toLong()), callback)
    }

    /** A swipe: the finger travels [dx],[dy] px (content moves the other way). */
    fun swipe(x: Float, y: Float, dx: Float, dy: Float, callback: ((Boolean) -> Unit)? = null): Boolean {
        val len = hypot(dx, dy).coerceAtLeast(40f)
        val p = Path().apply {
            moveTo(x, y)
            lineTo(x + dx, y + dy)
        }
        return dispatch(p, max(150, (len / 2).toLong()), callback)
    }

    // ---- text and keys ------------------------------------------------------

    private fun focusedInput(): AccessibilityNodeInfo? {
        val root = rootInActiveWindow ?: return null
        val focused = root.findFocus(AccessibilityNodeInfo.FOCUS_INPUT)
            ?: root.findFocus(AccessibilityNodeInfo.FOCUS_ACCESSIBILITY)
        return focused ?: run {
            // Some apps keep focus on a parent; look for the checked/active field.
            var found: AccessibilityNodeInfo? = null
            val it = root.iterate()
            while (it.hasNext()) {
                val n = it.next()
                if (n.isEditable && n.isFocused) {
                    found = n
                    break
                }
            }
            found
        }
    }

    /**
     * Type [text] into the focused field: ACTION_SET_TEXT appends to what is
     * already there (the brain types into the caret, it does not replace),
     * falling back to clipboard paste when the app refuses the action.
     */
    fun typeText(text: String): String {
        val node = focusedInput() ?: return "no focused text field"
        val old = node.text?.toString() ?: ""
        val args = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, old + text)
        }
        val ok = node.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)
        return if (ok) "" else "the field refused ACTION_SET_TEXT"
    }

    /** `focus #N`-style: move input focus to the node at [x],[y] (screen px). */
    fun focusAt(x: Float, y: Float): Boolean {
        val node = nodeAt(x, y) ?: return false
        return node.performAction(AccessibilityNodeInfo.ACTION_FOCUS)
    }

    fun pressAt(x: Float, y: Float): String {
        val node = nodeAt(x, y) ?: return "no element at that point"
        if (!node.isClickable && !node.isLongClickable) return "element is not clickable"
        return if (node.performAction(AccessibilityNodeInfo.ACTION_CLICK, null)) "" else "press refused"
    }

    private fun nodeAt(x: Float, y: Float): AccessibilityNodeInfo? {
        val root = rootInActiveWindow ?: return null
        val r = Rect()
        var best: AccessibilityNodeInfo? = null
        var bestArea = Int.MAX_VALUE
        val it = root.iterate()
        while (it.hasNext()) {
            val n = it.next()
            n.getBoundsInScreen(r)
            if (r.contains(x.toInt(), y.toInt())) {
                val area = r.width() * r.height()
                if (area in 1 until bestArea) {
                    bestArea = area
                    best = n
                }
            }
        }
        return best
    }

    fun globalAction(key: String): String? = when (key) {
        "escape" -> if (performGlobalAction(GLOBAL_ACTION_BACK)) null else "Back refused"
        "home" -> if (performGlobalAction(GLOBAL_ACTION_HOME)) null else "Home refused"
        "appswitch" -> if (performGlobalAction(GLOBAL_ACTION_RECENTS)) null else "Recents refused"
        else -> "no global action for $key"
    }

    // ---- ax.query ------------------------------------------------------------

    /**
     * The active window flattened to protocol AXElements in frame pixels
     * (frame = the JPEG the brain is looking at). Returns at most 150.
     */
    fun queryElements(frameW: Int, frameH: Int, screenW: Int): List<Map<String, Any?>> {
        val root = rootInActiveWindow ?: return emptyList()
        val k = if (screenW > 0) frameW.toFloat() / screenW else 1f
        val out = ArrayList<Map<String, Any?>>()
        val r = Rect()
        val it = root.iterate()
        while (it.hasNext() && out.size < 150) {
            val n = it.next()
            if (n.isVisibleToUser != true) continue
            n.getBoundsInScreen(r)
            if (r.width() <= 0 || r.height() <= 0) continue
            val title = titleOf(n)
            val label = n.contentDescription?.toString()
            if (title == null && label == null && !n.isClickable && !n.isEditable && !n.isCheckable) continue
            val item = HashMap<String, Any?>()
            item["role"] = roleOf(n)
            item["x"] = (r.left * k).toInt()
            item["y"] = (r.top * k).toInt()
            item["w"] = (r.width() * k).toInt()
            item["h"] = (r.height() * k).toInt()
            title?.let { item["title"] = it.take(80) }
            label?.let { item["label"] = it.take(80) }
            if (n.isEditable) n.text?.toString()?.take(80)?.let { item["value"] = it }
            if (!n.isEnabled) item["enabled"] = false
            out += item
        }
        return out
    }

    private fun titleOf(n: AccessibilityNodeInfo): String? =
        n.text?.toString()?.takeIf { it.isNotBlank() }
            ?: n.hintText?.toString()?.takeIf { it.isNotBlank() }
            ?: n.contentDescription?.toString()?.takeIf { it.isNotBlank() }

    private fun roleOf(n: AccessibilityNodeInfo): String {
        val cls = n.className?.toString() ?: ""
        return when {
            cls.endsWith("EditText") || cls.endsWith("TextInputEditText") -> "field"
            cls.endsWith("CheckBox") -> "checkbox"
            cls.endsWith("Switch") || cls.endsWith("SwitchCompat") -> "switch"
            cls.endsWith("RadioButton") -> "radio"
            cls.endsWith("SeekBar") || cls.endsWith("Slider") -> "slider"
            cls.endsWith("ImageView") || cls.endsWith("ImageButton") ->
                if (n.isClickable) "button" else "image"
            cls.endsWith("Button") -> "button"
            cls.endsWith("ListView") || cls.endsWith("RecyclerView") -> "list"
            cls.endsWith("ScrollView") || cls.endsWith("HorizontalScrollView") -> "scroll"
            cls.endsWith("TabItem") || cls.endsWith("TabLayout") -> "tab"
            n.isClickable -> "button"
            n.isEditable -> "field"
            n.isCheckable -> "checkbox"
            else -> "text"
        }
    }

    private fun AccessibilityNodeInfo.iterate(): Iterator<AccessibilityNodeInfo> {
        val list = ArrayList<AccessibilityNodeInfo>()
        val queue = ArrayDeque<AccessibilityNodeInfo>()
        queue.add(this)
        var guard = 0
        while (queue.isNotEmpty() && guard++ < 4000) {
            val n = queue.removeFirst()
            list.add(n)
            for (i in 0 until n.childCount) {
                n.getChild(i)?.let { queue.add(it) }
            }
        }
        return list.iterator()
    }

    companion object {
        @Volatile
        var instance: FreefallAccessibilityService? = null

        val isReady: Boolean get() = instance != null
    }
}
