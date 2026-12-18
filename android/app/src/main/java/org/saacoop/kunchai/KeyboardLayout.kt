// The keys of the touch keyboard and where they sit. Pure Kotlin, no Android classes, so the
// unit tests run it on the JVM. What a key does to the session is decided in KunchaiIme (which
// sends it on) and the Rust session (which decides); this file only says which key is where.
package org.saacoop.kunchai

/** What a key is; [KeySpec.text] is the character for [CHAR]. */
enum class KeyKind { CHAR, SHIFT, BACKSPACE, SPACE, ENTER, SYMBOLS, MORE_SYMBOLS, LETTERS, MODE, GLOBE }

/**
 * One key. [id] is unique on its page and names the key in the debug dump; [width] is in key
 * units (a letter key is 1, a row is 10). [longText] is typed by a long press and shown as a
 * hint in the corner.
 */
data class KeySpec(
    val id: String,
    val kind: KeyKind,
    val text: String = "",
    val width: Float = 1f,
    val longText: String? = null,
)

/** The pages of keys; the number row is on every page. */
enum class KeyPage { LETTERS, SYMBOLS, MORE_SYMBOLS }

/** What the comma key is in this field: URL fields get `/`, email fields `@`. */
enum class CommaKey(val text: String) { COMMA(","), SLASH("/"), AT("@") }

/** A rectangle in pixels. */
data class Box(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width get() = right - left
    val height get() = bottom - top
    val centerX get() = (left + right) / 2
    val centerY get() = (top + bottom) / 2
    fun contains(x: Float, y: Float) = x >= left && x < right && y >= top && y < bottom
}

/** A key placed on the keyboard: [hit] tiles its row without gaps, [face] is what is drawn. */
data class PlacedKey(val spec: KeySpec, val hit: Box, val face: Box)

object KeyboardLayout {
    const val ROW_UNITS = 10f

    private fun chars(s: String) = s.map { KeySpec(it.toString(), KeyKind.CHAR, it.toString()) }
    private fun charKeys(vararg s: String) = s.map { KeySpec(it, KeyKind.CHAR, it) }

    private val NUMBER_ROW = chars("1234567890")

    /** The mode key: kunchai or plain Latin. In the bottom row, and alone in the bar. */
    val MODE = KeySpec("mode", KeyKind.MODE, width = 1.25f)

    private fun bottomRow(page: KeyPage, comma: CommaKey) = listOf(
        if (page == KeyPage.LETTERS) {
            KeySpec("symbols", KeyKind.SYMBOLS, width = 1.5f)
        } else {
            KeySpec("letters", KeyKind.LETTERS, width = 1.5f)
        },
        KeySpec("globe", KeyKind.GLOBE),
        MODE,
        // A long press on the comma types the apostrophe, kunchai's syllable break.
        KeySpec("comma", KeyKind.CHAR, comma.text, longText = "'"),
        KeySpec("space", KeyKind.SPACE, width = 2.75f),
        KeySpec("period", KeyKind.CHAR, ".", longText = "?"),
        KeySpec("enter", KeyKind.ENTER, width = 1.5f),
    )

    /** The rows of [page], top to bottom, number row first. */
    fun rows(page: KeyPage, comma: CommaKey = CommaKey.COMMA): List<List<KeySpec>> = when (page) {
        KeyPage.LETTERS -> listOf(
            NUMBER_ROW,
            chars("qwertyuiop"),
            chars("asdfghjkl"),
            listOf(KeySpec("shift", KeyKind.SHIFT, width = 1.5f)) + chars("zxcvbnm") +
                KeySpec("backspace", KeyKind.BACKSPACE, width = 1.5f),
            bottomRow(page, comma),
        )
        KeyPage.SYMBOLS -> listOf(
            NUMBER_ROW,
            charKeys("@", "#", "฿", "_", "&", "-", "+", "(", ")", "/"),
            charKeys("*", "\"", "'", ":", ";", "!", "?", "%", "~"),
            listOf(KeySpec("more", KeyKind.MORE_SYMBOLS, width = 1.5f)) +
                charKeys("$", "=", "<", ">", "[", "]", "\\") +
                KeySpec("backspace", KeyKind.BACKSPACE, width = 1.5f),
            bottomRow(page, comma),
        )
        KeyPage.MORE_SYMBOLS -> listOf(
            NUMBER_ROW,
            charKeys("`", "|", "{", "}", "^", "€", "£", "¥", "°", "•"),
            charKeys("×", "÷", "±", "§", "¶", "©", "®", "™", "…"),
            listOf(KeySpec("more", KeyKind.MORE_SYMBOLS, width = 1.5f)) +
                charKeys("«", "»", "“", "”", "‘", "’", "¿") +
                KeySpec("backspace", KeyKind.BACKSPACE, width = 1.5f),
            bottomRow(page, comma),
        )
    }

    /**
     * Places the keys of [rows] in a box [width] px wide, starting at [top]. [heights] gives each
     * row's height in px, [gapX] and [gapY] the gaps between key faces, [side] the margin at each
     * side. A row narrower than [ROW_UNITS] is centred and its outer keys' hit boxes reach the
     * edge, so every point of the keys' area belongs to a key.
     */
    fun place(
        rows: List<List<KeySpec>>,
        width: Float,
        top: Float,
        heights: List<Float>,
        gapX: Float,
        gapY: Float,
        side: Float,
    ): List<PlacedKey> {
        require(rows.size == heights.size)
        val unit = (width - 2 * side) / ROW_UNITS
        val placed = ArrayList<PlacedKey>()
        var y = top
        for ((r, row) in rows.withIndex()) {
            val h = heights[r]
            val units = row.sumOf { it.width.toDouble() }.toFloat()
            var x = side + (ROW_UNITS - units) * unit / 2
            for ((i, key) in row.withIndex()) {
                val w = key.width * unit
                val hitLeft = if (i == 0) 0f else x
                val hitRight = if (i == row.lastIndex) width else x + w
                val face = Box(x + gapX / 2, y + gapY / 2, x + w - gapX / 2, y + h - gapY / 2)
                placed.add(PlacedKey(key, Box(hitLeft, y, hitRight, y + h), face))
                x += w
            }
            y += h
        }
        return placed
    }
}

/** Shift: off, on for the next letter, or locked. */
enum class ShiftState { OFF, ONCE, LOCKED }
