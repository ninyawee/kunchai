package org.saacoop.kunchai

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class EditorTrackerTest {
    private fun typed(vararg steps: (EditorTracker) -> Unit) = EditorTracker().apply {
        start(0, 0)
        finish()
        for (s in steps) s(this)
    }

    @Test
    fun theKeyboardsOwnEditsAreNotTheEditors() {
        val t = typed({ it.compose(1) }, { it.compose(2) }, { it.compose(3) })
        assertFalse(t.report(1, 1, 0, 1, 3))
        assertFalse(t.report(2, 2, 0, 2, 3))
        assertFalse(t.report(3, 3, 0, 3, 3))
    }

    @Test
    fun aLateReportOfACommitIsStillTheKeyboards() {
        // "kon" Space commits คน (2 units), then "k" composes before the commit is reported.
        val t = typed({ it.compose(3) }, { it.commit(2) }, { it.compose(1) })
        assertFalse(t.report(3, 3, 0, 3, 1))
        assertFalse(t.report(2, 2, -1, -1, 1))
        assertFalse(t.report(3, 3, 2, 3, 1))
    }

    @Test
    fun theAppFinishingTheCompositionIsTheEditors() {
        val t = typed({ it.compose(3) })
        assertFalse(t.report(3, 3, 0, 3, 3))
        assertTrue(t.report(3, 3, -1, -1, 3))
    }

    @Test
    fun aMovedCursorIsTheEditors() {
        val t = typed({ it.compose(3) })
        assertFalse(t.report(3, 3, 0, 3, 3))
        assertTrue(t.report(1, 1, 0, 3, 3))
    }

    @Test
    fun aSelectionIsReplacedByACommit() {
        val t = EditorTracker().apply { start(2, 5) }
        assertTrue(t.hasSelection)
        t.commit(1)
        assertFalse(t.report(3, 3, -1, -1, -1))
        assertFalse(t.hasSelection)
    }

    @Test
    fun afterAKeyEventItWaitsForAReportThatFits() {
        val t = typed({ it.lose() }, { it.compose(1) })
        // The key event's own report: not the editor's, and not yet a fit.
        assertFalse(t.report(4, 4, -1, -1, 1))
        assertFalse(t.known)
        assertFalse(t.report(5, 5, 4, 5, 1))
        assertTrue(t.known)
        t.compose(2)
        assertFalse(t.report(6, 6, 4, 6, 2))
        assertTrue(t.report(0, 0, 4, 6, 2))
    }

    @Test
    fun clearingTheComposingTextLeavesTheCursorWhereItBegan() {
        val t = typed({ it.compose(3) }, { it.compose(0) }, { it.finish() })
        assertFalse(t.composing)
        assertFalse(t.report(0, 0, -1, -1, -1))
    }

    @Test
    fun anAdoptedPositionIsTheNewStart() {
        val t = typed({ it.compose(3) })
        assertTrue(t.report(1, 1, 0, 3, 3))
        t.adopt(1, 1)
        t.finish()
        assertFalse(t.report(1, 1, -1, -1, -1))
        t.compose(1)
        assertFalse(t.report(2, 2, 1, 2, 1))
    }
}
