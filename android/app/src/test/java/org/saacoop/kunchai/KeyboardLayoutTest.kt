package org.saacoop.kunchai

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardLayoutTest {
    private fun placed(page: KeyPage, width: Float = 1080f) = KeyboardLayout.place(
        KeyboardLayout.rows(page),
        width,
        100f,
        listOf(110f, 140f, 140f, 140f, 140f),
        13f,
        21f,
        8f,
    )

    @Test
    fun everyRowIsTenUnitsAtMost() {
        for (page in KeyPage.entries) {
            for (row in KeyboardLayout.rows(page)) {
                assertTrue("$page: $row", row.sumOf { it.width.toDouble() } <= KeyboardLayout.ROW_UNITS + 1e-6)
            }
        }
    }

    @Test
    fun idsAreUniqueOnEachPage() {
        for (page in KeyPage.entries) {
            val ids = KeyboardLayout.rows(page).flatten().map { it.id }
            assertEquals(page.toString(), ids.size, ids.toSet().size)
        }
    }

    @Test
    fun theNumberRowAndTheNamedKeysAreOnEveryPage() {
        for (page in KeyPage.entries) {
            val ids = KeyboardLayout.rows(page).flatten().map { it.id }.toSet()
            for (id in listOf("1", "0", "backspace", "space", "enter", "globe", "mode", "comma", "period")) {
                assertTrue("$page has no $id", id in ids)
            }
        }
    }

    @Test
    fun hitBoxesTileTheKeysWithNoGapAndNoOverlap() {
        for (page in KeyPage.entries) {
            val keys = placed(page)
            // Every point of the area belongs to exactly one key.
            var y = 101f
            while (y < 100f + 110f + 4 * 140f) {
                var x = 0f
                while (x < 1080f) {
                    val hits = keys.count { it.hit.contains(x, y) }
                    assertEquals("$page at $x,$y", 1, hits)
                    x += 7f
                }
                y += 13f
            }
        }
    }

    @Test
    fun facesSitInsideTheirHitBoxes() {
        for (k in placed(KeyPage.LETTERS)) {
            assertTrue(k.spec.id, k.face.left >= k.hit.left && k.face.right <= k.hit.right)
            assertTrue(k.spec.id, k.face.top >= k.hit.top && k.face.bottom <= k.hit.bottom)
            assertTrue(k.spec.id, k.face.width > 0 && k.face.height > 0)
        }
    }

    @Test
    fun theCommaKeyFollowsTheField() {
        val keys = KeyboardLayout.rows(KeyPage.LETTERS, CommaKey.AT).flatten()
        assertEquals("@", keys.first { it.id == "comma" }.text)
    }
}
