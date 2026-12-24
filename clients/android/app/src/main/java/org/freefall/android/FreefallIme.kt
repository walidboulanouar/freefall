package org.freefall.android

import android.content.Context
import android.inputmethodservice.InputMethodService
import android.os.SystemClock
import android.provider.Settings
import android.view.KeyEvent
import android.view.View
import android.widget.TextView

/**
 * The Freefall keyboard: an InputMethodService whose only job is to send key
 * events an AccessibilityService cannot inject (return, backspace, ctrl
 * chords) through its InputConnection. The user enables it once in
 * Settings > System > Keyboard; the executor refuses `press`/`type` with a
 * clear error while it is off.
 *
 * `type` prefers ACTION_SET_TEXT through the accessibility service (works
 * without this keyboard); keys always come through here.
 */
class FreefallIme : InputMethodService() {

    override fun onCreate() {
        super.onCreate()
        instance = this
    }

    override fun onDestroy() {
        if (instance === this) instance = null
        super.onDestroy()
    }

    override fun onCreateInputView(): View {
        // A minimal bar so the method is selectable; the agent never types
        // through it by hand.
        val tv = TextView(this)
        tv.text = "Freefall"
        tv.setPadding(32, 48, 32, 48)
        return tv
    }

    /** Send one key with [metaState] (META_CTRL_ON etc. from held modifiers). */
    fun sendKey(keyCode: Int, metaState: Int): Boolean {
        val ic = currentInputConnection ?: return false
        val now = SystemClock.uptimeMillis()
        val down = KeyEvent(now, now, KeyEvent.ACTION_DOWN, keyCode, 0, metaState)
        val up = KeyEvent(now, now, KeyEvent.ACTION_UP, keyCode, 0, metaState)
        // sendKeyEvent posts both directions to the app.
        return ic.sendKeyEvent(down) && ic.sendKeyEvent(up)
    }

    fun commit(text: String): Boolean {
        val ic = currentInputConnection ?: return false
        return ic.commitText(text, 1)
    }

    fun finishComposing() {
        currentInputConnection?.finishComposing()
    }

    companion object {
        @Volatile
        var instance: FreefallIme? = null

        /** Is the Freefall keyboard enabled (any input method may be current)? */
        fun isOurImeEnabled(context: Context): Boolean {
            val enabled = Settings.Secure.getString(
                context.contentResolver,
                Settings.Secure.ENABLED_INPUT_METHODS,
            ) ?: return false
            return enabled.split(':').any { it.contains(FreefallIme::class.java.name) }
        }
    }
}
