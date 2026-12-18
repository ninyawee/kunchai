// Every size and colour of the keyboard, in one place. Sizes are in dp; KeyboardView converts.
package org.saacoop.kunchai

import android.content.res.Configuration

/** Sizes of the keyboard in dp, for one orientation. */
data class KeyboardDimens(
    /** The candidate strip above the keys. */
    val stripHeight: Float,
    /** The number row, always shown. */
    val numberRowHeight: Float,
    /** Each row of letters, and the bottom row. */
    val rowHeight: Float,
    /** Space between two keys, across and down. */
    val gapX: Float,
    val gapY: Float,
    /** Space at the left and right edge, and above the first row. */
    val sidePadding: Float,
    val topPadding: Float,
    val bottomPadding: Float,
    val keyRadius: Float,
    /** Text on letter keys, digits, other key labels (ไทย, ABC, ?123), and long-press hints. */
    val letterText: Float,
    val digitText: Float,
    val labelText: Float,
    val hintText: Float,
    /** Candidate text, and the smallest it may shrink to before the strip scrolls instead. */
    val candidateText: Float,
    val candidateMinText: Float,
    val candidatePadding: Float,
    val candidateMinWidth: Float,
    /** The row numbers shown while choosing. */
    val candidateNumberText: Float,
    /** Each of the two page buttons at the right end of the strip. */
    val pageButtonWidth: Float,
    /** The fade at an edge of the strip where a row is cut while it scrolls. */
    val stripFade: Float,
    /** The mode key in the bar, the strip alone that a hardware keyboard gets. */
    val barModeWidth: Float,
    /** Icons (Shift, Backspace, Enter, globe), as a square side. */
    val iconSize: Float,
) {
    /** The height of the keyboard without the system's insets. */
    val totalHeight: Float
        get() = stripHeight + topPadding + numberRowHeight + 4 * rowHeight + bottomPadding

    companion object {
        /** Keys tall enough for thumbs: about 9 mm on a phone held upright. */
        val PORTRAIT = KeyboardDimens(
            stripHeight = 48f, numberRowHeight = 44f, rowHeight = 54f,
            gapX = 5f, gapY = 8f, sidePadding = 3f, topPadding = 2f, bottomPadding = 4f,
            keyRadius = 7f, letterText = 23f, digitText = 20f, labelText = 15f, hintText = 11f,
            candidateText = 21f, candidateMinText = 15f, candidatePadding = 14f,
            candidateMinWidth = 52f, candidateNumberText = 11f, pageButtonWidth = 40f, stripFade = 28f,
            barModeWidth = 88f,
            iconSize = 22f,
        )

        /** Landscape leaves the app most of the short side. */
        val LANDSCAPE = KeyboardDimens(
            stripHeight = 36f, numberRowHeight = 30f, rowHeight = 36f,
            gapX = 5f, gapY = 4f, sidePadding = 6f, topPadding = 1f, bottomPadding = 2f,
            keyRadius = 6f, letterText = 19f, digitText = 16f, labelText = 13f, hintText = 9f,
            candidateText = 18f, candidateMinText = 14f, candidatePadding = 14f,
            candidateMinWidth = 52f, candidateNumberText = 10f, pageButtonWidth = 44f, stripFade = 28f,
            barModeWidth = 88f,
            iconSize = 18f,
        )

        fun of(configuration: Configuration): KeyboardDimens =
            if (configuration.orientation == Configuration.ORIENTATION_LANDSCAPE) LANDSCAPE else PORTRAIT
    }
}

/** The keyboard's colours, as ARGB, for the system's light or dark theme. */
data class KeyboardPalette(
    val background: Int,
    val key: Int,
    val keyPressed: Int,
    /** Shift, Backspace, the page and mode keys, globe. */
    val functionKey: Int,
    val functionKeyPressed: Int,
    /** The bottom edge under each key. */
    val keyShadow: Int,
    val text: Int,
    /** Long-press hints, row numbers, page arrows that cannot be used. */
    val hint: Int,
    /** Enter, and Shift when on. */
    val accent: Int,
    val accentPressed: Int,
    val accentText: Int,
    /** The highlighted candidate's background. */
    val highlight: Int,
    /** The raw Latin row. */
    val rawText: Int,
    val divider: Int,
) {
    companion object {
        val LIGHT = KeyboardPalette(
            background = 0xFFE8EBEF.toInt(),
            key = 0xFFFFFFFF.toInt(),
            keyPressed = 0xFFCDD3DB.toInt(),
            functionKey = 0xFFCFD5DD.toInt(),
            functionKeyPressed = 0xFFB3BBC6.toInt(),
            keyShadow = 0xFFB4BBC4.toInt(),
            text = 0xFF1A1E23.toInt(),
            hint = 0xFF6A7280.toInt(),
            accent = 0xFF1F4E79.toInt(),
            accentPressed = 0xFF173B5C.toInt(),
            accentText = 0xFFFFFFFF.toInt(),
            highlight = 0xFFCFE0F1.toInt(),
            rawText = 0xFF4E5764.toInt(),
            divider = 0xFFC9CFD7.toInt(),
        )

        val DARK = KeyboardPalette(
            background = 0xFF17191C.toInt(),
            key = 0xFF3B3E44.toInt(),
            keyPressed = 0xFF5A5E66.toInt(),
            functionKey = 0xFF2A2D32.toInt(),
            functionKeyPressed = 0xFF464A51.toInt(),
            keyShadow = 0xFF0B0C0E.toInt(),
            text = 0xFFECEEF1.toInt(),
            hint = 0xFF9BA2AD.toInt(),
            accent = 0xFF7DB2E3.toInt(),
            accentPressed = 0xFF5C93C7.toInt(),
            accentText = 0xFF0C1A27.toInt(),
            highlight = 0xFF2D4257.toInt(),
            rawText = 0xFFB0B7C1.toInt(),
            divider = 0xFF33363C.toInt(),
        )

        fun of(configuration: Configuration): KeyboardPalette =
            if ((configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES) {
                DARK
            } else {
                LIGHT
            }
    }
}

/** Timings of touch, in milliseconds. */
object KeyboardTiming {
    /** Backspace held: the first repeat, then one every [REPEAT_INTERVAL]. */
    const val REPEAT_DELAY = 400L
    const val REPEAT_INTERVAL = 50L
    /** Two taps on Shift this close lock the capitals. */
    const val DOUBLE_TAP = 350L
}
