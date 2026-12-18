// Tells the editor's own changes from the keyboard's. Pure Kotlin, tested on the JVM.
package org.saacoop.kunchai

/**
 * Where the editor's cursor and composing region are expected to be after each edit the
 * keyboard made, so that an onUpdateSelection report can be told apart: one the keyboard caused
 * (possibly late, after more keys were typed) or one the editor caused (the user moved the
 * cursor, the app finished the composition or changed the text). It holds positions in the
 * editor, in UTF-16 units, and nothing of the session's buffer.
 *
 * After an edit whose result cannot be known (a key event sent to the editor), it is "lost"
 * until a report fits what the keyboard shows; while lost, no report counts as the editor's.
 */
class EditorTracker {
    /** A cursor or selection and a composing region (-1, -1 when there is none). */
    data class State(val selStart: Int, val selEnd: Int, val composingStart: Int, val composingEnd: Int)

    private var current: State? = null
    private val expected = ArrayDeque<State>()

    /** Whether the keyboard last left a composing region in the editor. */
    var composing: Boolean = false
        private set

    /** Whether the positions are known. */
    val known: Boolean get() = current != null

    /** A new field: the cursor is where the editor said, and no composing region is ours. */
    fun start(selStart: Int, selEnd: Int) {
        expected.clear()
        composing = false
        current = if (selStart >= 0 && selEnd >= 0) {
            State(minOf(selStart, selEnd), maxOf(selStart, selEnd), -1, -1)
        } else {
            null
        }
        current?.let { expected.addLast(it) }
    }

    /** commitText([length] units): replaces the composing region, or else the selection. */
    fun commit(length: Int) {
        composing = false
        val c = current ?: return
        val at = if (c.composingStart >= 0) c.composingStart else c.selStart
        expect(State(at + length, at + length, -1, -1))
    }

    /** setComposingText([length] units, 1): replaces the composing region, or else the selection. */
    fun compose(length: Int) {
        composing = length > 0
        val c = current ?: return
        val at = if (c.composingStart >= 0) c.composingStart else c.selStart
        expect(State(at + length, at + length, at, at + length))
    }

    /** finishComposingText: the composing region's text stays, as plain text. */
    fun finish() {
        composing = false
        val c = current ?: return
        expect(State(c.selStart, c.selEnd, -1, -1))
    }

    /** An edit whose result is not known (a key event): lost until a report fits. */
    fun lose() {
        current = null
        expected.clear()
    }

    /** Whether there is a selection to replace, as far as is known. */
    val hasSelection: Boolean get() = current?.let { it.selStart != it.selEnd } ?: false

    /**
     * An onUpdateSelection report. [composingLength] is the UTF-16 length of what the keyboard
     * shows as composing text now, or -1 when it composes nothing. Returns true when the change
     * is the editor's own, not the keyboard's.
     */
    fun report(selStart: Int, selEnd: Int, composingStart: Int, composingEnd: Int, composingLength: Int): Boolean {
        val s = State(
            minOf(selStart, selEnd),
            maxOf(selStart, selEnd),
            if (composingStart < 0 || composingEnd < 0) -1 else minOf(composingStart, composingEnd),
            if (composingStart < 0 || composingEnd < 0) -1 else maxOf(composingStart, composingEnd),
        )
        val i = expected.indexOf(s)
        if (i >= 0) {
            repeat(i + 1) { expected.removeFirst() }
            if (expected.isEmpty()) current = s
            return false
        }
        if (current == null) {
            // Lost: take the report as the new start once it fits what the keyboard shows.
            val fits = if (composingLength < 0) {
                s.composingStart < 0
            } else {
                s.composingStart >= 0 && s.composingEnd - s.composingStart == composingLength &&
                    s.selStart == s.selEnd && s.selEnd == s.composingEnd
            }
            if (fits) {
                current = s
                expected.clear()
            }
            return false
        }
        // Known, and not something the keyboard did: the editor changed it.
        expected.clear()
        current = s
        return true
    }

    /** After the editor's own change: positions as the report gave them, nothing composing. */
    fun adopt(selStart: Int, selEnd: Int) {
        expected.clear()
        composing = false
        current = State(minOf(selStart, selEnd), maxOf(selStart, selEnd), -1, -1)
        current?.let { expected.addLast(it) }
    }

    private fun expect(s: State) {
        current = s
        if (expected.lastOrNull() != s) expected.addLast(s)
        while (expected.size > MAX_EXPECTED) expected.removeFirst()
    }

    private companion object {
        const val MAX_EXPECTED = 32
    }
}
