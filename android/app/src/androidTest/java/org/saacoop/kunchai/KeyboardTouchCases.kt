package org.saacoop.kunchai

import android.content.Context
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View

/**
 * The keyboard view's touch handling, with motion events made here: what `adb shell input`
 * cannot do, such as a second finger down before the first is up.
 */
class KeyboardTouchCases(private val context: Context) {
    private val typed = ArrayList<String>()
    private val listener = object : KeyboardView.Listener {
        override fun onAction(action: KeyboardView.Action) {
            typed.add(if (action is KeyboardView.Action.Char) String(Character.toChars(action.codepoint)) else action.toString())
        }
        override fun onRow(row: Int) { typed.add("row $row") }
        override fun onPage(next: Boolean) { typed.add(if (next) "next" else "prev") }
    }
    private lateinit var view: KeyboardView
    private val centres = HashMap<String, Pair<Float, Float>>()
    private val start = SystemClock.uptimeMillis()
    /** The keys the fingers of a case press, in the order they go down. */
    private var fingers = listOf<String>()

    private fun setUp(vararg keys: String) {
        fingers = keys.toList()
        view = KeyboardView(context, listener)
        view.measure(
            View.MeasureSpec.makeMeasureSpec(1080, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED),
        )
        view.layout(0, 0, 1080, view.measuredHeight)
        centres.clear()
        for (line in view.describe().lines()) {
            val f = line.split('\t')
            if (f.size >= 4 && f[0] == "key") centres[f[1]] = f[2].toFloat() to f[3].toFloat()
        }
        typed.clear()
    }

    /**
     * Sends one event; [down] lists the keys held during it, in pointer order. A finger keeps its
     * pointer id while it is down: the id is the place of its key in [fingers].
     */
    private fun send(action: Int, index: Int, vararg down: String) {
        val props = Array(down.size) { i ->
            MotionEvent.PointerProperties().apply { id = fingers.indexOf(down[i]); toolType = MotionEvent.TOOL_TYPE_FINGER }
        }
        val coords = Array(down.size) { i ->
            val (x, y) = centres.getValue(down[i])
            MotionEvent.PointerCoords().apply { this.x = x; this.y = y; pressure = 1f; size = 1f }
        }
        val masked = if (action == MotionEvent.ACTION_POINTER_DOWN || action == MotionEvent.ACTION_POINTER_UP) {
            action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        } else {
            action
        }
        val e = MotionEvent.obtain(start, SystemClock.uptimeMillis(), masked, down.size, props, coords, 0, 0, 1f, 1f, 0, 0, 0, 0)
        view.onTouchEvent(e)
        e.recycle()
    }

    private fun tap(key: String) {
        send(MotionEvent.ACTION_DOWN, 0, key)
        send(MotionEvent.ACTION_UP, 0, key)
    }

    fun run(case: (String, () -> Unit) -> Unit) {
        fun expect(wanted: List<String>) {
            if (typed != wanted) throw AssertionError("wanted $wanted, got $typed")
        }
        case("keyboard: a tap types its key when the finger lifts") {
            setUp("k")
            send(MotionEvent.ACTION_DOWN, 0, "k")
            expect(emptyList())
            send(MotionEvent.ACTION_UP, 0, "k")
            expect(listOf("k"))
        }
        case("keyboard: a second finger down before the first is up loses no key") {
            setUp("k", "o")
            send(MotionEvent.ACTION_DOWN, 0, "k")
            send(MotionEvent.ACTION_POINTER_DOWN, 1, "k", "o")
            send(MotionEvent.ACTION_POINTER_UP, 0, "k", "o")
            send(MotionEvent.ACTION_UP, 0, "o")
            expect(listOf("k", "o"))
        }
        case("keyboard: keys keep the order they went down in when lifted the other way round") {
            setUp("k", "o")
            send(MotionEvent.ACTION_DOWN, 0, "k")
            send(MotionEvent.ACTION_POINTER_DOWN, 1, "k", "o")
            send(MotionEvent.ACTION_POINTER_UP, 1, "k", "o")
            send(MotionEvent.ACTION_UP, 0, "k")
            expect(listOf("k", "o"))
        }
        case("keyboard: three fingers rolling over type three keys in order") {
            setUp("k", "o", "n")
            send(MotionEvent.ACTION_DOWN, 0, "k")
            send(MotionEvent.ACTION_POINTER_DOWN, 1, "k", "o")
            send(MotionEvent.ACTION_POINTER_DOWN, 2, "k", "o", "n")
            send(MotionEvent.ACTION_POINTER_UP, 0, "k", "o", "n")
            send(MotionEvent.ACTION_POINTER_UP, 0, "o", "n")
            send(MotionEvent.ACTION_UP, 0, "n")
            expect(listOf("k", "o", "n"))
        }
        case("keyboard: a cancelled touch types nothing") {
            setUp("k")
            send(MotionEvent.ACTION_DOWN, 0, "k")
            send(MotionEvent.ACTION_CANCEL, 0, "k")
            expect(emptyList())
        }
        case("keyboard: Backspace acts when pressed") {
            setUp("backspace")
            send(MotionEvent.ACTION_DOWN, 0, "backspace")
            expect(listOf("Backspace"))
            send(MotionEvent.ACTION_UP, 0, "backspace")
            expect(listOf("Backspace"))
        }
        case("keyboard: Shift capitalizes the next letter only") {
            setUp("shift", "k")
            tap("shift")
            tap("k")
            tap("k")
            expect(listOf("K", "k"))
        }
        case("keyboard: Shift held while a letter is typed capitalizes it") {
            setUp("shift", "k")
            send(MotionEvent.ACTION_DOWN, 0, "shift")
            send(MotionEvent.ACTION_POINTER_DOWN, 1, "shift", "k")
            send(MotionEvent.ACTION_POINTER_UP, 1, "shift", "k")
            send(MotionEvent.ACTION_UP, 0, "shift")
            tap("k")
            expect(listOf("K", "k"))
        }
        case("keyboard: Space, Enter, the mode and globe keys are reported, not typed") {
            setUp("space", "enter", "mode", "globe")
            for (k in listOf("space", "enter", "mode", "globe")) tap(k)
            expect(listOf("Space", "Enter(shifted=false)", "Mode", "Globe"))
        }
    }
}
