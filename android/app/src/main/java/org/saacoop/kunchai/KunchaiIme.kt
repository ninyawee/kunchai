// The input method service: one engine and one session for the service's life. Every key and
// tap goes to the session, and the editor is updated from what the session says (commit, then
// composing text); the keyboard shows the session's view. See docs/spec.md, "Android shell".
package org.saacoop.kunchai

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.inputmethodservice.InputMethodService
import android.os.Build
import android.util.Log
import android.view.InputDevice
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import androidx.core.content.ContextCompat
import java.io.IOException

class KunchaiIme : InputMethodService(), KeyboardView.Listener {
    private var engine: KunchaiEngine? = null
    private var session: KunchaiSession? = null
    private var keyboard: KeyboardView? = null

    private var field = Field.NONE
    /** Plain Latin in this field, by the user's choice (the mode key) or the field's kind. */
    private var latin = false
    private val tracker = EditorTracker()
    /** The hardware keys whose key-down the service took; their key-up is taken too. */
    private val taken = TakenKeys()
    private var reportedDead = false
    /** The window was asked for and has not come since; it is asked for once. */
    private var askedToShow = false
    private var debugReceiver: BroadcastReceiver? = null

    private val prefs by lazy { getSharedPreferences(PREFS, Context.MODE_PRIVATE) }

    override fun onCreate() {
        super.onCreate()
        try {
            val lexicon = try {
                Lexicon.install(this)
            } catch (e: IOException) {
                Log.w(TAG, "the lexicon could not be copied out of the APK", e)
                Lexicon.file(this)
            }
            val e = KunchaiEngine.open(lexicon, filesDir)
            if (e.lexiconError.isNotEmpty()) Log.w(TAG, e.lexiconError) else Log.i(TAG, e.lexiconInfo)
            if (e.memoryError.isNotEmpty()) Log.w(TAG, e.memoryError)
            engine = e
            session = e.newSession()
        } catch (t: Throwable) {
            // No engine (the library did not load): the keyboard still types plain Latin.
            Log.e(TAG, "the kunchai engine could not be opened; typing plain Latin", t)
        }
        if (BuildConfig.DEBUG) registerDebugDump()
    }

    override fun onDestroy() {
        debugReceiver?.let { unregisterReceiver(it) }
        debugReceiver = null
        // Closing saves the memory and waits for the disk.
        engine?.close()
        engine = null
        session = null
        super.onDestroy()
    }

    // ---- Views ------------------------------------------------------------------------------

    override fun onCreateInputView(): View =
        KeyboardView(this, this).also {
            keyboard = it
            it.stripOnly = keysSuppressed()
            it.startField(field)
            it.show(display(session?.view()))
        }

    /** The app's own field stays in sight in landscape too. */
    override fun onEvaluateFullscreenMode(): Boolean = false

    // ---- With a hardware keyboard: the bar alone ----------------------------------------------
    //
    // With a hardware keyboard attached and "Use on-screen keyboard" off, Android shows no
    // keyboard. In a field that can compose kunchai then shows its one view as a bar: the
    // candidates while composing, else the mode key, and no other key. The bar comes the way
    // a touch keyboard does, when the app asks for the keyboard (a tap on the field): on
    // every Android that request reaches the service. Asking for the window itself is kept
    // for a field whose app never asked; from Android 16 that request is not passed on while
    // an earlier one of the app's still stands, so it cannot be the only way.
    //
    // The bar is the input view and not InputMethodService's candidates view: a window shown
    // for that one alone is not put on screen by Android 15 (the request carries no window,
    // and the system pairs it with one that asked for the keyboard before).

    /** Whether Android would show no keys here: a hardware keyboard types. */
    private fun keysSuppressed(): Boolean = !super.onEvaluateInputViewShown()

    /** Whether the bar alone is this field's keyboard: no keys, and a field that can compose. */
    private fun barOnly(): Boolean = keysSuppressed() && session != null && !field.plain

    override fun onEvaluateInputViewShown(): Boolean = barOnly() || super.onEvaluateInputViewShown()

    override fun onShowInputRequested(flags: Int, configChange: Boolean): Boolean =
        barOnly() || super.onShowInputRequested(flags, configChange)

    /**
     * Asks the system for this keyboard's window in the field that has focus, when it is not
     * on screen: once, until it has been hidden again or a composition has ended.
     */
    private fun wantOnScreen() {
        if (isInputViewShown || askedToShow) return
        askedToShow = true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            requestShowSelf(0)
        } else {
            val token = window.window?.attributes?.token ?: return
            @Suppress("DEPRECATION")
            inputMethodManager().showSoftInputFromInputMethod(token, 0)
        }
    }

    // ---- A field starts and ends ------------------------------------------------------------

    override fun onStartInput(attribute: EditorInfo, restarting: Boolean) {
        super.onStartInput(attribute, restarting)
        field = Field.of(attribute.inputType, attribute.imeOptions)
        latin = field.startsLatin || prefs.getBoolean(PREF_LATIN, false)
        session?.let {
            it.reset()
            it.setLearning(field.learns)
        }
        tracker.start(attribute.initialSelStart, attribute.initialSelEnd)
        // A composing region left in this field from before (the keyboard could not clear it
        // when the field lost focus) is the app's text now: nothing will replace it.
        currentInputConnection?.finishComposingText()
        tracker.finish()
        render(session?.view())
        // The bar has nothing to show in a field that can compose nothing.
        if (isInputViewShown && keysSuppressed() && !barOnly()) requestHideSelf(0)
    }

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        keyboard?.stripOnly = keysSuppressed()
        keyboard?.startField(field)
        render(session?.view())
    }

    override fun onFinishInput() {
        // The Latin typed so far stays in the field as plain text. Android itself finishes the
        // composition when the app's connection closes (leaving the app), often before this
        // runs, so removing it instead would happen only sometimes.
        endComposition()
        super.onFinishInput()
    }

    override fun onWindowHidden() {
        super.onWindowHidden()
        askedToShow = false
        saveMemory()
    }

    private fun saveMemory() {
        val why = engine?.saveMemory() ?: return
        if (why.isNotEmpty()) Log.w(TAG, why)
    }

    // ---- The editor changed under the keyboard ----------------------------------------------

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        super.onUpdateSelection(oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd)
        val view = session?.view()
        val shown = if (view != null && view.composing && tracker.composing) view.preedit.length else -1
        if (!tracker.report(newSelStart, newSelEnd, candidatesStart, candidatesEnd, shown)) return
        // The user moved the cursor, or the app finished the composition or changed the text:
        // start again from here. The composing text, if any is left, stays as the app's text,
        // and nothing the session held is committed.
        tracker.adopt(newSelStart, newSelEnd)
        if (candidatesStart >= 0) {
            currentInputConnection?.finishComposingText()
            tracker.finish()
        }
        render(session?.reset())
    }

    /**
     * Ends the composition without converting it: the Latin typed stays as plain text, the
     * session forgets it, and nothing is learned.
     */
    private fun endComposition() {
        val s = session ?: return
        val ic = currentInputConnection
        if (tracker.composing && ic != null) {
            ic.finishComposingText()
            tracker.finish()
        }
        render(s.reset())
    }

    // ---- Keys -------------------------------------------------------------------------------

    /** Whether keys go to the session here. */
    private fun composes(): Boolean = session != null && !field.plain && !latin

    override fun onAction(action: KeyboardView.Action) {
        when (action) {
            is KeyboardView.Action.Char -> {
                if (composes()) toSession(SessionKey.char(action.codepoint)) { typeChar(action.codepoint) }
                else typeChar(action.codepoint)
            }
            KeyboardView.Action.Space ->
                if (composes()) toSession(SessionKey.SPACE) { typeChar(' '.code) } else typeChar(' '.code)
            is KeyboardView.Action.Enter -> {
                val key = if (action.shifted) SessionKey.SHIFT_ENTER else SessionKey.ENTER
                if (composes()) toSession(key) { enter() } else enter()
            }
            KeyboardView.Action.Backspace ->
                if (composes()) toSession(SessionKey.BACKSPACE) { deleteBack() } else deleteBack()
            KeyboardView.Action.Mode -> switchMode()
            KeyboardView.Action.Globe -> nextKeyboard()
            KeyboardView.Action.GlobeLong -> pickKeyboard()
        }
    }

    override fun onRow(row: Int) {
        val s = session ?: return
        if (!composes()) return
        apply(s.select(row), null)
    }

    override fun onPage(next: Boolean) {
        if (!composes()) return
        toSession(if (next) SessionKey.PAGE_DOWN else SessionKey.PAGE_UP, null)
    }

    /** Sends [key] to the session and applies what it says; [passOn] types the key if not consumed. */
    private fun toSession(key: SessionKey, passOn: (() -> Unit)?) {
        val s = session ?: return
        apply(s.key(key), passOn)
    }

    /**
     * The editor follows the session: its commit first, then its composing text (or none);
     * then, if the key was not consumed, the key itself.
     */
    private fun apply(view: SessionView, passOn: (() -> Unit)?) {
        val ic = currentInputConnection
        if (ic != null) {
            ic.beginBatchEdit()
            if (view.commit.isNotEmpty()) {
                ic.commitText(view.commit, 1)
                tracker.commit(view.commit.length)
            }
            if (view.composing) {
                ic.setComposingText(view.preedit, 1)
                tracker.compose(view.preedit.length)
            } else if (tracker.composing) {
                ic.setComposingText("", 1)
                tracker.compose(0)
                ic.finishComposingText()
                tracker.finish()
            }
            if (!view.consumed) passOn?.invoke()
            ic.endBatchEdit()
        }
        if (view.dead && !reportedDead) {
            reportedDead = true
            Log.w(TAG, "the session failed and is disabled; keys now pass through")
        }
        render(view)
    }

    /** Types one character straight into the editor. */
    private fun typeChar(codepoint: Int) {
        val ic = currentInputConnection ?: return
        if (field.keyEventsOnly && codepoint < 0x10000) {
            sendKeyChar(codepoint.toChar())
            tracker.lose()
            return
        }
        val s = String(Character.toChars(codepoint))
        ic.commitText(s, 1)
        tracker.commit(s.length)
    }

    /** Enter when the session did not take it: the editor's action, else a new line. */
    private fun enter() {
        val ic = currentInputConnection ?: return
        if (field.enterAction != EditorInfo.IME_ACTION_NONE) {
            ic.performEditorAction(field.enterAction)
        } else if (field.multiLine) {
            ic.commitText("\n", 1)
            tracker.commit(1)
        } else {
            sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
            tracker.lose()
        }
    }

    /** Backspace when the session did not take it: the selection, else what is before the cursor. */
    private fun deleteBack() {
        val ic = currentInputConnection ?: return
        if (tracker.hasSelection) {
            ic.commitText("", 1)
            tracker.commit(0)
        } else {
            // A key event, so the editor deletes a whole emoji or a selection we do not know of.
            sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
            tracker.lose()
        }
    }

    private fun switchMode() {
        if (field.plain) return
        // A buffer stays as the Latin typed, and typing goes on in the other mode.
        endComposition()
        latin = !latin
        if (!field.startsLatin) prefs.edit().putBoolean(PREF_LATIN, latin).apply()
        render(session?.view())
    }

    private fun nextKeyboard() {
        val switched = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            switchToNextInputMethod(false)
        } else {
            val token = window.window?.attributes?.token
            @Suppress("DEPRECATION")
            token != null && inputMethodManager().switchToNextInputMethod(token, false)
        }
        if (!switched) pickKeyboard()
    }

    private fun pickKeyboard() = inputMethodManager().showInputMethodPicker()

    private fun inputMethodManager() = getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager

    // ---- A hardware keyboard ----------------------------------------------------------------

    /**
     * A key of a hardware keyboard: to the session where the field composes, read by position
     * when the keyboard's layout is not a Latin one ([SessionKey.hardware]); where nothing
     * composes, typed by position on such a layout and otherwise left to the app
     * ([SessionKey.route]).
     */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val took = keyCode != KeyEvent.KEYCODE_BACK && hardwareKey(event)
        taken.down(keyCode, took)
        return took || super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean =
        taken.up(keyCode) || super.onKeyUp(keyCode, event)

    /** Does what [SessionKey.route] says of the key; false when the key is the app's. */
    private fun hardwareKey(event: KeyEvent): Boolean {
        val hard = SessionKey.fromKeyEvent(event)
        // In plain Latin the bar holds the mode key, the only sign of the mode and the only
        // way out of it: typing brings it back as a composition does.
        if (hard?.key?.code == SessionKey.CHAR && barOnly() && !composes()) wantOnScreen()
        return when (val step = SessionKey.route(hard, composes(), field.keyEventsOnly)) {
            HardwareStep.PassOn -> false
            is HardwareStep.Type -> {
                if (currentInputConnection == null) return false
                typeChar(step.codepoint)
                true
            }
            is HardwareStep.ToSession -> {
                val s = session ?: return false
                val view = s.key(step.key)
                apply(view, if (step.typed != 0) ({ typeChar(step.typed) }) else null)
                // A key the app handles itself: where it leaves the cursor is not known.
                if (!view.consumed && step.typed == 0) tracker.lose()
                view.consumed || step.typed != 0
            }
        }
    }

    // ---- Showing ----------------------------------------------------------------------------

    private fun display(view: SessionView?) = KeyboardView.Display(
        session = if (composes()) view else null,
        kunchai = composes(),
        modeLocked = field.plain || session == null,
        field = field,
    )

    /**
     * Shows [view], the session's view after the last call, on the keyboard. A composition
     * with the window hidden (keys from a hardware keyboard) asks for the window: the bar,
     * or the whole keyboard where Android shows the keys and the user had dismissed them.
     */
    private fun render(view: SessionView?) {
        val d = display(view)
        keyboard?.show(d)
        if (d.session?.composing == true) wantOnScreen() else askedToShow = false
    }

    // ---- Debug builds: what the emulator tests read -----------------------------------------

    private fun registerDebugDump() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val out = StringBuilder()
                out.append("ime\tshown=").append(if (isInputViewShown) 1 else 0)
                    .append("\tsuppressed=").append(if (keysSuppressed()) 1 else 0)
                    .append("\tcomposes=").append(if (composes()) 1 else 0)
                    .append("\tlatin=").append(if (latin) 1 else 0)
                    .append("\tplain=").append(if (field.plain) 1 else 0)
                    .append("\tlearns=").append(if (field.learns) 1 else 0)
                    .append("\tenter=").append(field.enterAction)
                    .append('\n')
                describeKeyboards(out)
                keyboard?.let { out.append(it.describe()) }
                resultData = out.toString()
            }
        }
        ContextCompat.registerReceiver(
            this, receiver, IntentFilter(DEBUG_DUMP), "android.permission.DUMP", null, ContextCompat.RECEIVER_EXPORTED,
        )
        debugReceiver = receiver
    }

    /**
     * One line per hardware keyboard with letter keys: `hardware id external latin k name`,
     * where `latin` is [SessionKey.isLatin] of its layout and `k` is what its K key gives (6b
     * for k; e32 on Thai Kedmanee).
     */
    private fun describeKeyboards(out: StringBuilder) {
        for (id in InputDevice.getDeviceIds()) {
            val device = InputDevice.getDevice(id) ?: continue
            if (device.isVirtual || device.keyboardType != InputDevice.KEYBOARD_TYPE_ALPHABETIC) continue
            val map = device.keyCharacterMap
            val external = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && device.isExternal
            out.append("hardware\tid=").append(id)
                .append("\texternal=").append(if (external) 1 else 0)
                .append("\tlatin=").append(if (SessionKey.isLatin(map::get)) 1 else 0)
                .append("\tk=").append(Integer.toHexString(map.get(KeyEvent.KEYCODE_K, 0)))
                .append("\tname=").append(device.name).append('\n')
        }
    }

    private companion object {
        const val TAG = "kunchai"
        const val PREFS = "keyboard"
        const val PREF_LATIN = "latin"
        /** Debug builds answer this broadcast (from the shell, which holds DUMP) with [KeyboardView.describe]. */
        const val DEBUG_DUMP = "org.saacoop.kunchai.debug.DUMP"
    }
}
