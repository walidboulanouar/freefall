package org.freefall.android

/**
 * The two coordinate spaces of a session:
 *
 * - frame pixels: the JPEG the brain sees and writes coordinates in;
 * - screen pixels: what AccessibilityService.dispatchGesture touches.
 *
 * The client scales every incoming coordinate by frameW/screenW (uniform,
 * the JPEG keeps the screen aspect ratio). [pt] converts screen pixels to
 * the display points the brain's DisplayInfo uses (px / density).
 */
class FrameGeometry {
    @Volatile
    var frameW: Int = 0
        private set

    @Volatile
    var frameH: Int = 0
        private set

    @Volatile
    var screenW: Int = 0
        private set

    @Volatile
    var screenH: Int = 0
        private set

    @Volatile
    var density: Float = 1f

    fun updateScreen(w: Int, h: Int, density: Float) {
        screenW = w
        screenH = h
        this.density = density
    }

    fun updateFrame(w: Int, h: Int) {
        frameW = w
        frameH = h
    }

    /** Frame px -> screen px. Before the first frame: identity. */
    fun toScreenX(x: Float): Float = if (frameW > 0) x * screenW / frameW else x

    fun toScreenY(y: Float): Float = if (frameH > 0) y * screenH / frameH else y

    /** Screen px -> frame px (accessibility bounds into the model's space). */
    fun toFrame(x: Float): Float = if (screenW > 0) x * frameW / screenW else x

    /** Screen px -> display points for client.state.pointer. */
    fun toPt(px: Float): Float = px / density
}
