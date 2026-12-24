package org.freefall.android

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.Gravity
import android.view.WindowManager
import android.widget.FrameLayout

/**
 * The drawing layer for the `draw` capability: a system overlay that shows
 * the model's boxes, arrows, badges, labels and the answer card over any
 * app. Lines arrive as ordinary `computer.commands` lines (never posting
 * input; acknowledged with observed.via = "overlay").
 *
 * Coordinates in the lines are frame pixels; they are converted to screen
 * pixels once, when the shape is parsed ([FrameGeometry.toScreenX]).
 */
class DrawOverlay(private val context: Context, private val geometry: FrameGeometry) {

    private data class Shape(
        val kind: String,
        val id: String?,
        val color: Int,
        val width: Float,
        val nums: FloatArray,
        val text: String?,
        val label: String?,
    )

    private val shapes = ArrayList<Shape>()
    private val view = OverlayView()
    private var attached = false

    private val windowManager =
        context.getSystemService(Context.WINDOW_SERVICE) as WindowManager

    private fun params() = WindowManager.LayoutParams(
        WindowManager.LayoutParams.MATCH_PARENT,
        WindowManager.LayoutParams.MATCH_PARENT,
        WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
        android.graphics.PixelFormat.TRANSLUCENT,
    ).apply {
        gravity = Gravity.TOP or Gravity.START
        x = 0
        y = 0
    }

    fun attach() {
        if (attached) return
        runCatching { windowManager.addView(view, params()) }
        attached = true
    }

    fun detach() {
        if (!attached) return
        runCatching { windowManager.removeView(view) }
        attached = false
        shapes.clear()
    }

    val isEmpty: Boolean get() = shapes.isEmpty()

    /**
     * Parse and show one draw line. Returns null on success or a
     * `bad_command:` error the brain can show the model.
     */
    fun render(line: String): String? {
        attach()
        val tokens = tokenizeLine(line) ?: return "bad_command: malformed drawing line"
        if (tokens.isEmpty()) return "bad_command: empty drawing line"
        val verb = tokens[0]
        if (verb == "clear") {
            shapes.clear()
            view.invalidate()
            return null
        }
        if (verb == "erase") {
            val id = tokens.getOrNull(1)?.removePrefix("@")
                ?: return "bad_command: erase needs @id"
            shapes.removeAll { it.id == id }
            view.invalidate()
            return null
        }
        // Options: @id color=... width=N keep (speed= is accepted, ignored).
        var id: String? = null
        var color = DEFAULT_COLOR
        var width = DEFAULT_WIDTH
        val nums = ArrayList<Float>()
        val texts = ArrayList<String>()
        for (t in tokens.drop(1)) {
            when {
                t.startsWith("@") && id == null -> id = t.drop(1)
                t.startsWith("color=") -> color = parseColor(t.drop(6)) ?: color
                t.startsWith("width=") -> width = (t.drop(6).toFloatOrNull() ?: width).coerceIn(1f, 24f)
                t == "keep" || t.startsWith("speed=") -> Unit
                t.startsWith("#") -> Unit // element refs: no element tables on Android
                else -> {
                    val n = t.toFloatOrNull()
                    if (n != null && texts.isEmpty()) nums += n else texts += t
                }
            }
        }
        val shape = when (verb) {
            "box", "highlight" -> if (nums.size == 4) Shape("box", id, color, width, nums.toFloatArray(), null, texts.firstOrNull())
                else return "bad_command: box X Y W H \"label\""
            "circle" -> if (nums.size == 3) Shape("circle", id, color, width, nums.toFloatArray(), null, null)
                else return "bad_command: circle X Y R"
            "ellipse" -> if (nums.size == 4) Shape("ellipse", id, color, width, nums.toFloatArray(), null, null)
                else return "bad_command: ellipse X Y W H"
            "line" -> if (nums.size == 4) Shape("line", id, color, width, nums.toFloatArray(), null, null)
                else return "bad_command: line X1 Y1 X2 Y2"
            "arrow" -> if (nums.size == 4) Shape("arrow", id, color, width, nums.toFloatArray(), null, texts.firstOrNull())
                else return "bad_command: arrow X1 Y1 X2 Y2 \"label\""
            "point" -> if (nums.size == 2) Shape("point", id, color, width, nums.toFloatArray(), null, texts.firstOrNull())
                else return "bad_command: point X Y \"label\""
            "stroke" -> if (nums.size >= 4 && nums.size % 2 == 0) Shape("stroke", id, color, width, nums.toFloatArray(), null, null)
                else return "bad_command: stroke X1 Y1 X2 Y2 ..."
            "pen", "marker" -> if (nums.size >= 4 && nums.size % 2 == 0) Shape("pen", id, color, width, nums.toFloatArray(), null, null)
                else return "bad_command: pen X Y DX DY ..."
            "step" -> if (nums.size == 3) Shape("step", id, color, width, nums.toFloatArray(), null, texts.getOrNull(1) ?: texts.getOrNull(0))
                else return "bad_command: step K X Y \"label\""
            "label" -> if (nums.size == 2) Shape("label", id, color, width, nums.toFloatArray(), null, texts.firstOrNull())
                else return "bad_command: label X Y \"text\""
            "card", "answer" -> Shape("card", id, color, width, nums.toFloatArray(), texts.joinToString(" "), null)
            else -> return null // unknown verb: let the brain's own checks answer
        }
        // Step puts its number first: nums = [K, x, y] but the label text
        // parsing above may have captured K as text; normalize below.
        shapes += shape
        // Keep the overlay light: the brain allows 24 on screen.
        while (shapes.size > 24) shapes.removeAt(0)
        view.invalidate()
        return null
    }

    private fun parseColor(spec: String): Int? = when (spec.lowercase()) {
        "red" -> Color.parseColor("#FF3B30")
        "orange" -> Color.parseColor("#FF8A00")
        "yellow" -> Color.parseColor("#FFCC00")
        "green" -> Color.parseColor("#34C759")
        "blue" -> Color.parseColor("#0A84FF")
        "purple" -> Color.parseColor("#BF5AF2")
        "white" -> Color.WHITE
        "black" -> Color.BLACK
        else -> if (spec.startsWith("#") && (spec.length == 7 || spec.length == 9)) {
            runCatching { Color.parseColor(spec) }.getOrNull()
        } else null
    }

    private inner class OverlayView : FrameLayout(context) {
        init {
            // FrameLayout sets WILL_NOT_DRAW by default; this view draws its
            // own canvas, so it must not skip onDraw.
            setWillNotDraw(false)
        }

        private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
        private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 34f
        }
        private val badgePaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val cardPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xE6101418.toInt() }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            for (s in shapes) {
                stroke.color = s.color
                stroke.strokeWidth = s.width * geometry.density
                fill.color = s.color
                // Raw numbers; x/y go through frame->screen below (step's K
                // is a badge number and never converted).
                val n = s.nums
                val sx = { v: Float -> geometry.toScreenX(v) }
                val sy = { v: Float -> geometry.toScreenY(v) }
                when (s.kind) {
                    "box" -> canvas.drawRect(
                        sx(n[0]), sy(n[1]), sx(n[0] + n[2]), sy(n[1] + n[3]), stroke,
                    )
                    "circle" -> {
                        val cx = sx(n[0]); val cy = sy(n[1])
                        val r = n[2] * (geometry.screenW.toFloat() / geometry.frameW.coerceAtLeast(1))
                        canvas.drawCircle(cx, cy, r, stroke)
                    }
                    "ellipse" -> canvas.drawOval(
                        RectF(sx(n[0]), sy(n[1]), sx(n[0] + n[2]), sy(n[1] + n[3])), stroke,
                    )
                    "line" -> canvas.drawLine(sx(n[0]), sy(n[1]), sx(n[2]), sy(n[3]), stroke)
                    "arrow", "point" -> {
                        val x1 = sx(n[0]); val y1 = sy(n[1])
                        // point: a short arrow ending at the target with its label.
                        val x2 = if (s.kind == "point") x1 else sx(n[2])
                        val y2 = if (s.kind == "point") y1 - 80 * geometry.density else sy(n[3])
                        canvas.drawLine(x1, y1, x2, y2, stroke)
                        drawHead(canvas, x1, y1, x2, y2, stroke)
                        s.label?.let { drawLabel(canvas, it, x1, y1) }
                    }
                    "stroke" -> {
                        val p = Path()
                        p.moveTo(sx(n[0]), sy(n[1]))
                        var i = 2
                        while (i + 1 < n.size) {
                            p.lineTo(sx(n[i]), sy(n[i + 1]))
                            i += 2
                        }
                        canvas.drawPath(p, stroke)
                    }
                    "pen" -> {
                        // Relative moves: first pair is an absolute start.
                        val p = Path()
                        var x = n[0]; var y = n[1]
                        p.moveTo(sx(x), sy(y))
                        var i = 2
                        while (i + 1 < n.size) {
                            x += n[i]; y += n[i + 1]
                            p.lineTo(sx(x), sy(y))
                            i += 2
                        }
                        stroke.strokeWidth = (if (s.kind == "pen") s.width else s.width * 2) * geometry.density
                        canvas.drawPath(p, stroke)
                    }
                    "step" -> {
                        // nums = [K, x, y] as parsed (K came through as a number).
                        val k = n[0].toInt()
                        val cx = sx(n[1]); val cy = sy(n[2])
                        val r = 26f * geometry.density
                        badgePaint.color = s.color
                        canvas.drawCircle(cx, cy, r, badgePaint)
                        val txt = k.toString()
                        val tw = textPaint.measureText(txt)
                        textPaint.textSize = 30f * geometry.density
                        canvas.drawText(
                            txt, cx - tw / 2, cy + textPaint.textSize / 3, textPaint,
                        )
                        s.label?.let { drawLabel(canvas, it, cx + r + 8, cy) }
                    }
                    "label" -> s.label?.let { drawLabel(canvas, it, sx(n[0]), sy(n[1])) }
                    "card" -> drawCard(canvas, sx(n.getOrNull(0) ?: 60f), sy(n.getOrNull(1) ?: 60f), s.text ?: s.label ?: "")
                }
            }
        }

        private fun drawHead(canvas: Canvas, x1: Float, y1: Float, x2: Float, y2: Float, paint: Paint) {
            val angle = Math.atan2((y2 - y1).toDouble(), (x2 - x1).toDouble())
            val head = 18.0 * geometry.density
            val a1 = angle + Math.PI / 5
            val a2 = angle - Math.PI / 5
            canvas.drawLine(
                x2, y2,
                (x2 + head * Math.cos(a1)).toFloat(), (y2 + head * Math.sin(a1)).toFloat(), paint,
            )
            canvas.drawLine(
                x2, y2,
                (x2 + head * Math.cos(a2)).toFloat(), (y2 + head * Math.sin(a2)).toFloat(), paint,
            )
        }

        private fun drawLabel(canvas: Canvas, text: String, x: Float, y: Float) {
            textPaint.textSize = 30f * geometry.density
            val pad = 10f * geometry.density
            val w = textPaint.measureText(text) + pad * 2
            val h = textPaint.textSize + pad * 2
            fill.color = 0xCC101418.toInt()
            canvas.drawRoundRect(RectF(x, y - h, x + w, y), 8f * geometry.density, 8f * geometry.density, fill)
            canvas.drawText(text, x + pad, y - pad - textPaint.textSize / 3, textPaint)
        }

        private fun drawCard(canvas: Canvas, x: Float, y: Float, text: String) {
            textPaint.textSize = 32f * geometry.density
            val lines = text.split('\n')
            val pad = 24f * geometry.density
            var maxW = 0f
            for (l in lines) maxW = maxOf(maxW, textPaint.measureText(l))
            val lh = textPaint.textSize * 1.35f
            val w = maxW + pad * 2
            val h = lh * lines.size + pad * 2
            val left = x.coerceAtMost(geometry.screenW - w - 8f)
            val top = y.coerceAtMost(geometry.screenH - h - 8f)
            val rect = RectF(left, top, left + w, top + h)
            canvas.drawRoundRect(rect, 16f * geometry.density, 16f * geometry.density, cardPaint)
            var ty = top + pad + textPaint.textSize
            for (l in lines) {
                canvas.drawText(l, left + pad, ty, textPaint)
                ty += lh
            }
        }
    }

    companion object {
        private const val DEFAULT_COLOR = 0xFFFF8A00.toInt()
        private const val DEFAULT_WIDTH = 3f
    }
}
