// The touch keyboard: the candidate strip and the keys, drawn on one Canvas. It shows what the
// service gives it (the session's last view, the mode, the field) and reports touches as
// actions; it decides nothing about what a key does to the text. Only the page of keys shown
// and Shift live here, as they belong to the keys and not to the text. With a hardware
// keyboard it is the strip alone, a bar: the candidates, or the mode key when there are none.
package org.saacoop.kunchai

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import kotlin.math.abs
import kotlin.math.max

@SuppressLint("ViewConstructor")
class KeyboardView(
    context: Context,
    private val listener: Listener,
) : View(context) {

    /** What a touch asks for. The service decides what it does. */
    sealed interface Action {
        data class Char(val codepoint: Int) : Action
        data object Space : Action
        data class Enter(val shifted: Boolean) : Action
        data object Backspace : Action
        data object Mode : Action
        data object Globe : Action
        data object GlobeLong : Action
    }

    interface Listener {
        fun onAction(action: Action)
        /** A tap on row [row] of the strip's page. */
        fun onRow(row: Int)
        /** A tap on the strip's next ([next]) or previous page button. */
        fun onPage(next: Boolean)
    }

    /** What to show, all from the service: the session's last view, the mode and the field. */
    data class Display(
        /** The session's view after the last call; null when the session is not used. */
        val session: SessionView?,
        /** kunchai composes Thai (true) or the keys type plain Latin (false). */
        val kunchai: Boolean,
        /** The mode key does nothing in this field (password, number). */
        val modeLocked: Boolean,
        val field: Field,
    )

    private val density = resources.displayMetrics.density
    private val dimens = KeyboardDimens.of(resources.configuration)
    private val palette = KeyboardPalette.of(resources.configuration)
    private fun dp(v: Float) = v * density

    /**
     * Only the candidate strip, as a bar: a hardware keyboard types. While nothing is composed
     * the bar holds the mode key, which says which mode the keyboard is in and changes it.
     */
    var stripOnly = false
        set(value) {
            if (field == value) return
            field = value
            for (p in pointers.values) stopTimers(p)
            pointers.clear()
            placeKeys()
            requestLayout()
            invalidate()
        }

    private var display = Display(null, true, false, Field.NONE)
    private var page = KeyPage.LETTERS
    var shift = ShiftState.OFF
        private set
    private var lastShiftTap = 0L

    private var keys: List<PlacedKey> = emptyList()
    private var insetLeft = 0
    private var insetRight = 0
    private var insetBottom = 0
    private var insetsReport = ""

    // ---- Paint ----------------------------------------------------------------------------
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val candidate = Paint(Paint.ANTI_ALIAS_FLAG)
    private val italic = Typeface.create(Typeface.DEFAULT, Typeface.ITALIC)
    private val rect = RectF()
    private val metrics = Paint.FontMetrics()
    private val fadeLeft = Paint()
    private val fadeRight = Paint()
    private val bounds = Rect()
    private val path = Path()

    // ---- The strip ------------------------------------------------------------------------
    private class Cell(val row: Int, val text: String, val raw: Boolean, var left: Float, var right: Float)

    private var cells: List<Cell> = emptyList()
    private var candidateSize = 0f
    private var candidateBaseline = 0f
    private var stripScroll = 0f
    private var stripContent = 0f

    // ---- Touch ----------------------------------------------------------------------------
    private class Pointer(
        val id: Int,
        val key: PlacedKey?,
        val inStrip: Boolean,
        val downX: Float,
        val downScroll: Float,
    ) {
        var fired = false
        var scrolling = false
        var longPress: Runnable? = null
        var repeat: Runnable? = null
    }

    private val pointers = LinkedHashMap<Int, Pointer>()
    private val handler = Handler(Looper.getMainLooper())
    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop
    private val longPressTimeout = ViewConfiguration.getLongPressTimeout().toLong()

    init {
        isHapticFeedbackEnabled = true
        setBackgroundColor(palette.background)
    }

    // ---- What the service sets --------------------------------------------------------------

    /** A new field: its first page, Shift off. */
    fun startField(field: Field) {
        page = field.startPage
        shift = ShiftState.OFF
        stripScroll = 0f
        display = display.copy(field = field)
        placeKeys()
        invalidate()
    }

    fun show(next: Display) {
        val rowsChanged = next.session?.rows != display.session?.rows ||
            next.session?.composing != display.session?.composing
        val commaChanged = next.field.comma != display.field.comma
        display = next
        if (commaChanged || stripOnly) placeKeys()
        layoutStrip(resetScroll = rowsChanged)
        invalidate()
    }

    // ---- Size -------------------------------------------------------------------------------

    /**
     * A view added to a window that is already laid out is not given the window's insets
     * until they next change: the service makes this view when the keyboard is first shown,
     * which can be long after its window was made (for another app's field, where a hardware
     * keyboard typed and nothing was shown). Without them the bar sat under the navigation
     * bar's buttons.
     */
    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        requestApplyInsets()
    }

    override fun onApplyWindowInsets(insets: WindowInsets): WindowInsets {
        val (l, r, b) = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // The tappable element covers the back and switcher buttons Android draws for an
            // input method in gesture navigation, which is taller than the gesture bar itself.
            val i = insets.getInsets(
                WindowInsets.Type.navigationBars() or WindowInsets.Type.tappableElement() or WindowInsets.Type.displayCutout(),
            )
            Triple(i.left, i.right, i.bottom)
        } else {
            @Suppress("DEPRECATION")
            Triple(insets.systemWindowInsetLeft, insets.systemWindowInsetRight, insets.systemWindowInsetBottom)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            fun d(t: Int) = insets.getInsets(t).toString()
            insetsReport = "nav=${d(WindowInsets.Type.navigationBars())} tappable=${d(WindowInsets.Type.tappableElement())} " +
                "gestures=${d(WindowInsets.Type.mandatorySystemGestures())} cutout=${d(WindowInsets.Type.displayCutout())} " +
                "bars=${d(WindowInsets.Type.systemBars())}"
        }
        if (l != insetLeft || r != insetRight || b != insetBottom) {
            insetLeft = l
            insetRight = r
            insetBottom = b
            requestLayout()
        }
        return insets
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec)
        val height = dp(if (stripOnly) dimens.stripHeight else dimens.totalHeight).toInt() + insetBottom
        setMeasuredDimension(width, height)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        placeKeys()
        layoutStrip(resetScroll = false)
    }

    private fun placeKeys() {
        if (width == 0) {
            keys = emptyList()
            return
        }
        if (stripOnly) {
            // The bar: the mode key at its end while there are no candidates to show.
            val w = dp(dimens.barModeWidth)
            val right = width - insetRight - dp(dimens.sidePadding)
            val face = Box(right - w, dp(dimens.gapY) / 2, right, stripHeight - dp(dimens.gapY) / 2)
            keys = if (composing || display.modeLocked) {
                emptyList()
            } else {
                listOf(PlacedKey(KeyboardLayout.MODE, Box(right - w, 0f, width.toFloat(), stripHeight), face))
            }
            return
        }
        val inner = (width - insetLeft - insetRight).toFloat()
        val heights = listOf(dimens.numberRowHeight, dimens.rowHeight, dimens.rowHeight, dimens.rowHeight, dimens.rowHeight)
            .map { dp(it) }
        val placed = KeyboardLayout.place(
            KeyboardLayout.rows(page, display.field.comma),
            inner,
            dp(dimens.stripHeight + dimens.topPadding),
            heights,
            dp(dimens.gapX),
            dp(dimens.gapY),
            dp(dimens.sidePadding),
        )
        val dx = insetLeft.toFloat()
        keys = placed.map { k ->
            val hitLeft = if (k.hit.left <= 0f) 0f else k.hit.left + dx
            val hitRight = if (k.hit.right >= inner) width.toFloat() else k.hit.right + dx
            PlacedKey(
                k.spec,
                Box(hitLeft, k.hit.top, hitRight, k.hit.bottom),
                Box(k.face.left + dx, k.face.top, k.face.right + dx, k.face.bottom),
            )
        }
    }

    // ---- The strip's layout -----------------------------------------------------------------

    private val stripHeight get() = dp(dimens.stripHeight)
    private val composing get() = display.session?.composing == true
    private val stripLeft get() = insetLeft + dp(dimens.sidePadding)
    private val pagesLeft get() = width - insetRight - dp(dimens.sidePadding) - 2 * dp(dimens.pageButtonWidth)
    private val stripRight get() = if (composing) pagesLeft else width - insetRight - dp(dimens.sidePadding)

    private fun layoutStrip(resetScroll: Boolean) {
        val s = display.session
        if (s == null || !s.composing || width == 0) {
            cells = emptyList()
            stripScroll = 0f
            return
        }
        val area = stripRight - stripLeft
        val pad = dp(dimens.candidatePadding)
        val minWidth = dp(dimens.candidateMinWidth)
        val numberWidth = if (s.choosing) dp(dimens.candidateNumberText) else 0f
        fun widths(size: Float): List<Float> {
            candidate.textSize = size
            return s.rows.map { max(minWidth, candidate.measureText(it.text) + 2 * pad + numberWidth) }
        }
        var size = dp(dimens.candidateText)
        var w = widths(size)
        val natural = w.sum()
        if (natural > area) {
            // Shrink every row alike, down to the smallest size; past that the strip scrolls.
            size = max(dp(dimens.candidateMinText), size * area / natural)
            w = widths(size)
        }
        val total = w.sum()
        val extra = if (total < area && w.isNotEmpty()) (area - total) / w.size else 0f
        var x = 0f
        cells = s.rows.mapIndexed { i, row ->
            val cw = w[i] + extra
            Cell(i, row.text, row.isRaw, x, x + cw).also { x += cw }
        }
        stripContent = x
        candidateSize = size
        candidateBaseline = thaiBaseline(candidate, size, 0f, stripHeight)
        val fade = dp(dimens.stripFade)
        val clear = palette.background and 0x00FFFFFF
        fadeLeft.shader = LinearGradient(stripLeft, 0f, stripLeft + fade, 0f, palette.background, clear, Shader.TileMode.CLAMP)
        fadeRight.shader = LinearGradient(stripRight - fade, 0f, stripRight, 0f, clear, palette.background, Shader.TileMode.CLAMP)
        if (resetScroll) stripScroll = 0f
        // Keep the highlighted row in sight.
        cells.getOrNull(s.highlight)?.let { c ->
            if (c.right - stripScroll > area) stripScroll = c.right - area
            if (c.left < stripScroll) stripScroll = c.left
        }
        stripScroll = stripScroll.coerceIn(0f, max(0f, stripContent - area))
    }

    /**
     * The baseline that centres Thai text of [size] in a box from [top] to [bottom]: measured on
     * stacked marks (above and below the consonant) so every row shares one baseline and none
     * is clipped.
     */
    private fun thaiBaseline(paint: Paint, size: Float, top: Float, bottom: Float): Float {
        paint.textSize = size
        paint.getTextBounds(THAI_EXTENT, 0, THAI_EXTENT.length, bounds)
        return top + (bottom - top - bounds.height()) / 2 - bounds.top
    }

    // ---- Drawing ----------------------------------------------------------------------------

    override fun onDraw(canvas: Canvas) {
        drawStrip(canvas)
        for (k in keys) drawKey(canvas, k, pointers.values.any { it.key === k })
    }

    private fun drawStrip(canvas: Canvas) {
        val s = display.session ?: return
        if (!s.composing) return
        val h = stripHeight
        val left = stripLeft
        val right = stripRight
        canvas.save()
        canvas.clipRect(left, 0f, right, h)
        canvas.translate(left - stripScroll, 0f)
        candidate.textSize = candidateSize
        candidate.textAlign = Paint.Align.CENTER
        for ((i, c) in cells.withIndex()) {
            if (c.row == s.highlight) {
                fill.color = palette.highlight
                rect.set(c.left + dp(2f), dp(5f), c.right - dp(2f), h - dp(5f))
                canvas.drawRoundRect(rect, dp(8f), dp(8f), fill)
            }
            val numberWidth = if (s.choosing) dp(dimens.candidateNumberText) else 0f
            if (s.choosing) {
                text.textSize = dp(dimens.candidateNumberText)
                text.color = palette.hint
                text.typeface = Typeface.DEFAULT
                canvas.drawText("${c.row + 1}", c.left + dp(dimens.candidatePadding) * 0.6f + numberWidth / 2, dp(16f), text)
            }
            candidate.color = if (c.raw) palette.rawText else palette.text
            candidate.typeface = if (c.raw) italic else Typeface.DEFAULT
            canvas.drawText(c.text, (c.left + c.right + numberWidth) / 2, candidateBaseline, candidate)
            if (i < cells.lastIndex && c.row != s.highlight && cells[i + 1].row != s.highlight) {
                fill.color = palette.divider
                canvas.drawRect(c.right - dp(0.5f), h * 0.3f, c.right + dp(0.5f), h * 0.7f, fill)
            }
        }
        canvas.restore()
        // Fade the edge a row is cut at while the strip scrolls.
        val area = right - left
        val fade = dp(dimens.stripFade)
        if (stripContent > area) {
            if (stripScroll > 0f) canvas.drawRect(left, 0f, left + fade, h, fadeLeft)
            if (stripScroll < stripContent - area - 1f) canvas.drawRect(right - fade, 0f, right, h, fadeRight)
        }
        // The page buttons.
        val bw = dp(dimens.pageButtonWidth)
        val px = pagesLeft
        drawChevron(canvas, px + bw / 2, h / 2, left = true, enabled = s.hasPrevPage)
        drawChevron(canvas, px + bw * 1.5f, h / 2, left = false, enabled = s.hasNextPage)
    }

    private fun drawChevron(canvas: Canvas, cx: Float, cy: Float, left: Boolean, enabled: Boolean) {
        stroke.color = if (enabled) palette.text else palette.divider
        stroke.strokeWidth = dp(2f)
        val u = dp(dimens.iconSize) / 24f
        val d = if (left) 1f else -1f
        path.reset()
        path.moveTo(cx + d * 3f * u, cy - 6f * u)
        path.lineTo(cx - d * 3f * u, cy)
        path.lineTo(cx + d * 3f * u, cy + 6f * u)
        canvas.drawPath(path, stroke)
    }

    private fun drawKey(canvas: Canvas, k: PlacedKey, pressed: Boolean) {
        val spec = k.spec
        val f = k.face
        val radius = dp(dimens.keyRadius)
        val accent = spec.kind == KeyKind.ENTER
        val function = when (spec.kind) {
            KeyKind.CHAR, KeyKind.SPACE -> false
            else -> true
        }
        fill.color = palette.keyShadow
        rect.set(f.left, f.top + dp(1f), f.right, f.bottom + dp(1f))
        canvas.drawRoundRect(rect, radius, radius, fill)
        fill.color = when {
            accent -> if (pressed) palette.accentPressed else palette.accent
            function -> if (pressed) palette.functionKeyPressed else palette.functionKey
            else -> if (pressed) palette.keyPressed else palette.key
        }
        rect.set(f.left, f.top, f.right, f.bottom)
        canvas.drawRoundRect(rect, radius, radius, fill)

        val ink = if (accent) palette.accentText else palette.text
        val cx = f.centerX
        val cy = f.centerY
        when (spec.kind) {
            KeyKind.CHAR -> {
                val label = if (shift != ShiftState.OFF && page == KeyPage.LETTERS) spec.text.uppercase() else spec.text
                val digit = spec.text.length == 1 && spec.text[0].isDigit()
                val size = dp(if (digit) dimens.digitText else dimens.letterText)
                drawLabel(canvas, label, cx, f.top, f.bottom, size, ink)
                spec.longText?.let {
                    text.textSize = dp(dimens.hintText)
                    text.color = palette.hint
                    canvas.drawText(it, f.right - dp(7f), f.top + dp(dimens.hintText) + dp(2f), text)
                }
            }
            KeyKind.SPACE -> {
                val label = when {
                    display.field.plain -> ""
                    display.kunchai -> resources.getString(R.string.key_space_kunchai)
                    else -> resources.getString(R.string.key_space_latin)
                }
                drawLabel(canvas, label, cx, f.top, f.bottom, dp(dimens.labelText) * 0.9f, palette.hint)
            }
            KeyKind.SYMBOLS -> drawLabel(canvas, "?123", cx, f.top, f.bottom, dp(dimens.labelText), ink)
            KeyKind.LETTERS -> drawLabel(canvas, "ABC", cx, f.top, f.bottom, dp(dimens.labelText), ink)
            KeyKind.MORE_SYMBOLS -> drawLabel(
                canvas, if (page == KeyPage.SYMBOLS) "=\\<" else "?123", cx, f.top, f.bottom, dp(dimens.labelText), ink,
            )
            KeyKind.MODE -> drawMode(canvas, f)
            KeyKind.SHIFT -> drawShift(canvas, cx, cy, ink)
            KeyKind.BACKSPACE -> drawBackspace(canvas, cx, cy, ink)
            KeyKind.ENTER -> drawEnter(canvas, cx, cy, ink)
            KeyKind.GLOBE -> drawGlobe(canvas, cx, cy, ink)
        }
    }

    /** Text centred in a key, on a baseline that leaves room for Thai marks above and below. */
    private fun drawLabel(canvas: Canvas, label: String, cx: Float, top: Float, bottom: Float, size: Float, color: Int) {
        if (label.isEmpty()) return
        text.textSize = size
        text.color = color
        text.typeface = Typeface.DEFAULT
        // One baseline for every label of a size, so the letters line up: Latin centres on the
        // font's ascent and descent, Thai on its stacked marks.
        val baseline = if (label.any { it in '\u0E00'..'\u0E7F' }) {
            thaiBaseline(text, size, top, bottom)
        } else {
            text.getFontMetrics(metrics)
            (top + bottom) / 2 - (metrics.ascent + metrics.descent) / 2
        }
        canvas.drawText(label, cx, baseline, text)
    }

    /** The mode key: ก and A side by side, the one in use bright. */
    private fun drawMode(canvas: Canvas, f: Box) {
        val size = dp(dimens.labelText) * 1.15f
        val on = palette.text
        val off = palette.hint
        val locked = display.modeLocked
        val thai = display.kunchai && !locked
        val gap = f.width * 0.2f
        drawLabel(canvas, "ก", f.centerX - gap, f.top, f.bottom, size, if (thai) on else off)
        drawLabel(canvas, "A", f.centerX + gap, f.top, f.bottom, size, if (!thai && !locked) on else off)
        fill.color = palette.hint
        canvas.drawRect(f.centerX - dp(0.5f), f.top + f.height * 0.32f, f.centerX + dp(0.5f), f.bottom - f.height * 0.32f, fill)
    }

    private fun iconStroke(color: Int) {
        stroke.color = color
        stroke.strokeWidth = dp(1.8f)
        stroke.style = Paint.Style.STROKE
    }

    /** Moves [path] from a 24-unit box centred on (cx, cy). */
    private fun pathOf(cx: Float, cy: Float, vararg points: Float, close: Boolean = false): Path {
        val u = dp(dimens.iconSize) / 24f
        path.reset()
        for (i in points.indices step 2) {
            val x = cx + (points[i] - 12f) * u
            val y = cy + (points[i + 1] - 12f) * u
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        if (close) path.close()
        return path
    }

    private fun drawShift(canvas: Canvas, cx: Float, cy: Float, color: Int) {
        iconStroke(color)
        val p = pathOf(cx, cy, 12f, 3.5f, 20.5f, 12.5f, 15.5f, 12.5f, 15.5f, 19f, 8.5f, 19f, 8.5f, 12.5f, 3.5f, 12.5f, close = true)
        if (shift != ShiftState.OFF) {
            fill.color = color
            canvas.drawPath(p, fill)
        }
        canvas.drawPath(p, stroke)
        if (shift == ShiftState.LOCKED) {
            canvas.drawPath(pathOf(cx, cy, 8.5f, 22f, 15.5f, 22f), stroke)
        }
    }

    private fun drawBackspace(canvas: Canvas, cx: Float, cy: Float, color: Int) {
        iconStroke(color)
        canvas.drawPath(pathOf(cx, cy, 8f, 5f, 21.5f, 5f, 21.5f, 19f, 8f, 19f, 2f, 12f, close = true), stroke)
        canvas.drawPath(pathOf(cx, cy, 11.5f, 9f, 17.5f, 15f), stroke)
        canvas.drawPath(pathOf(cx, cy, 17.5f, 9f, 11.5f, 15f), stroke)
    }

    private fun drawEnter(canvas: Canvas, cx: Float, cy: Float, color: Int) {
        iconStroke(color)
        when (display.field.enterAction) {
            EditorInfo.IME_ACTION_SEARCH -> {
                val u = dp(dimens.iconSize) / 24f
                canvas.drawCircle(cx + (10.5f - 12f) * u, cy + (10.5f - 12f) * u, 5.5f * u, stroke)
                canvas.drawPath(pathOf(cx, cy, 14.6f, 14.6f, 20f, 20f), stroke)
            }
            EditorInfo.IME_ACTION_DONE -> canvas.drawPath(pathOf(cx, cy, 4.5f, 12.5f, 9.5f, 17.5f, 19.5f, 7f), stroke)
            EditorInfo.IME_ACTION_GO, EditorInfo.IME_ACTION_NEXT, EditorInfo.IME_ACTION_SEND -> {
                canvas.drawPath(pathOf(cx, cy, 4f, 12f, 19.5f, 12f), stroke)
                canvas.drawPath(pathOf(cx, cy, 13.5f, 6f, 19.5f, 12f, 13.5f, 18f), stroke)
            }
            EditorInfo.IME_ACTION_PREVIOUS -> {
                canvas.drawPath(pathOf(cx, cy, 20f, 12f, 4.5f, 12f), stroke)
                canvas.drawPath(pathOf(cx, cy, 10.5f, 6f, 4.5f, 12f, 10.5f, 18f), stroke)
            }
            else -> {
                canvas.drawPath(pathOf(cx, cy, 19.5f, 5f, 19.5f, 13.5f, 5f, 13.5f), stroke)
                canvas.drawPath(pathOf(cx, cy, 9.5f, 9f, 5f, 13.5f, 9.5f, 18f), stroke)
            }
        }
    }

    private fun drawGlobe(canvas: Canvas, cx: Float, cy: Float, color: Int) {
        iconStroke(color)
        val u = dp(dimens.iconSize) / 24f
        canvas.drawCircle(cx, cy, 8.5f * u, stroke)
        rect.set(cx - 3.6f * u, cy - 8.5f * u, cx + 3.6f * u, cy + 8.5f * u)
        canvas.drawOval(rect, stroke)
        canvas.drawPath(pathOf(cx, cy, 3.5f, 12f, 20.5f, 12f), stroke)
        canvas.drawPath(pathOf(cx, cy, 4.9f, 7.6f, 19.1f, 7.6f), stroke)
        canvas.drawPath(pathOf(cx, cy, 4.9f, 16.4f, 19.1f, 16.4f), stroke)
    }

    // ---- Touch ------------------------------------------------------------------------------

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val i = event.actionIndex
                down(event.getPointerId(i), event.getX(i), event.getY(i))
            }
            MotionEvent.ACTION_MOVE -> {
                for (i in 0 until event.pointerCount) move(event.getPointerId(i), event.getX(i))
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val i = event.actionIndex
                up(event.getPointerId(i), event.getX(i), event.getY(i))
            }
            MotionEvent.ACTION_CANCEL -> {
                for (p in pointers.values) stopTimers(p)
                pointers.clear()
                invalidate()
            }
        }
        return true
    }

    private fun down(id: Int, x: Float, y: Float) {
        val key = keys.firstOrNull { it.hit.contains(x, y) }
        if (key == null) {
            if ((y < stripHeight || stripOnly) && pointers.values.none { it.inStrip }) {
                pointers[id] = Pointer(id, null, true, x, stripScroll)
            }
            return
        }
        // A new finger down types the keys the other fingers still hold, in the order they went
        // down, so fast two-thumb typing loses no key and keeps the order.
        for (p in pointers.values) {
            p.repeat?.let { handler.removeCallbacks(it) }
            if (!p.fired && p.key != null && p.key.spec.kind != KeyKind.SHIFT) {
                stopTimers(p)
                p.fired = true
                fire(p.key.spec)
            }
        }
        val p = Pointer(id, key, false, x, 0f)
        pointers[id] = p
        performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        when (key.spec.kind) {
            KeyKind.SHIFT -> {
                p.fired = true
                tapShift()
                p.longPress = Runnable { shift = ShiftState.LOCKED; invalidate() }
                    .also { handler.postDelayed(it, longPressTimeout) }
            }
            KeyKind.BACKSPACE -> {
                p.fired = true
                listener.onAction(Action.Backspace)
                val repeat = object : Runnable {
                    override fun run() {
                        if (pointers[id] !== p) return
                        listener.onAction(Action.Backspace)
                        handler.postDelayed(this, KeyboardTiming.REPEAT_INTERVAL)
                    }
                }
                p.repeat = repeat
                handler.postDelayed(repeat, KeyboardTiming.REPEAT_DELAY)
            }
            else -> {
                val long = longAction(key.spec)
                if (long != null) {
                    p.longPress = Runnable {
                        if (pointers[id] === p && !p.fired) {
                            p.fired = true
                            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            long()
                        }
                    }.also { handler.postDelayed(it, longPressTimeout) }
                }
            }
        }
        invalidate()
    }

    private fun move(id: Int, x: Float) {
        val p = pointers[id] ?: return
        if (!p.inStrip) return
        val area = stripRight - stripLeft
        if (!p.scrolling && abs(x - p.downX) > touchSlop && stripContent > area) p.scrolling = true
        if (p.scrolling) {
            stripScroll = (p.downScroll - (x - p.downX)).coerceIn(0f, max(0f, stripContent - area))
            invalidate()
        }
    }

    private fun up(id: Int, x: Float, y: Float) {
        val p = pointers.remove(id) ?: return
        stopTimers(p)
        if (p.inStrip) {
            if (!p.scrolling && y < stripHeight + touchSlop) tapStrip(x)
        } else if (!p.fired && p.key != null) {
            p.fired = true
            fire(p.key.spec)
        }
        invalidate()
    }

    private fun stopTimers(p: Pointer) {
        p.longPress?.let { handler.removeCallbacks(it) }
        p.repeat?.let { handler.removeCallbacks(it) }
        p.longPress = null
        p.repeat = null
    }

    private fun tapStrip(x: Float) {
        val s = display.session ?: return
        if (!s.composing) return
        val bw = dp(dimens.pageButtonWidth)
        if (x >= pagesLeft) {
            val next = x >= pagesLeft + bw
            if (if (next) s.hasNextPage else s.hasPrevPage) {
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                listener.onPage(next)
            }
            return
        }
        if (x < stripLeft) return
        val cx = x - stripLeft + stripScroll
        val cell = cells.firstOrNull { cx >= it.left && cx < it.right } ?: return
        performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        listener.onRow(cell.row)
    }

    private fun tapShift() {
        val now = SystemClock.uptimeMillis()
        shift = when (shift) {
            ShiftState.OFF -> ShiftState.ONCE
            ShiftState.ONCE -> if (now - lastShiftTap < KeyboardTiming.DOUBLE_TAP) ShiftState.LOCKED else ShiftState.OFF
            ShiftState.LOCKED -> ShiftState.OFF
        }
        lastShiftTap = now
        invalidate()
    }

    private fun longAction(spec: KeySpec): (() -> Unit)? = when {
        spec.kind == KeyKind.GLOBE -> { { listener.onAction(Action.GlobeLong) } }
        spec.longText != null -> { { typeChar(spec.longText) } }
        else -> null
    }

    private fun fire(spec: KeySpec) {
        when (spec.kind) {
            KeyKind.CHAR -> typeChar(spec.text)
            KeyKind.SPACE -> listener.onAction(Action.Space)
            KeyKind.ENTER -> {
                listener.onAction(Action.Enter(shifted = shift != ShiftState.OFF))
                if (shift == ShiftState.ONCE) shift = ShiftState.OFF
            }
            KeyKind.MODE -> listener.onAction(Action.Mode)
            KeyKind.GLOBE -> listener.onAction(Action.Globe)
            KeyKind.SYMBOLS -> setPage(KeyPage.SYMBOLS)
            KeyKind.LETTERS -> setPage(KeyPage.LETTERS)
            KeyKind.MORE_SYMBOLS -> setPage(if (page == KeyPage.SYMBOLS) KeyPage.MORE_SYMBOLS else KeyPage.SYMBOLS)
            KeyKind.SHIFT, KeyKind.BACKSPACE -> Unit
        }
        invalidate()
    }

    private fun typeChar(s: String) {
        val t = if (shift != ShiftState.OFF && page == KeyPage.LETTERS) s.uppercase() else s
        var i = 0
        while (i < t.length) {
            val cp = t.codePointAt(i)
            listener.onAction(Action.Char(cp))
            i += Character.charCount(cp)
        }
        if (shift == ShiftState.ONCE && page == KeyPage.LETTERS) shift = ShiftState.OFF
    }

    private fun setPage(next: KeyPage) {
        page = next
        // Leaving the letters keeps no one-shot Shift behind.
        if (shift == ShiftState.ONCE) shift = ShiftState.OFF
        for (p in pointers.values) stopTimers(p)
        pointers.clear()
        placeKeys()
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        for (p in pointers.values) stopTimers(p)
        pointers.clear()
    }

    // ---- Debug ------------------------------------------------------------------------------

    /**
     * Every key and candidate with its rectangle in screen pixels, one per line, tab-separated,
     * for the emulator tests (debug builds only call it). `key id cx cy left top right bottom`,
     * `row n cx cy visible raw text`, `pagebutton prev|next cx cy enabled`.
     */
    fun describe(): String {
        val loc = IntArray(2)
        getLocationOnScreen(loc)
        val ox = loc[0].toFloat()
        val oy = loc[1].toFloat()
        fun n(v: Float) = v.toInt().toString()
        val out = StringBuilder()
        out.append("keyboard\tpage=").append(page).append("\tshift=").append(shift)
            .append("\tkunchai=").append(if (display.kunchai) 1 else 0)
            .append("\tplain=").append(if (display.field.plain) 1 else 0)
            .append("\tattached=").append(if (isAttachedToWindow && isShown) 1 else 0)
            .append("\tkeys=").append(if (stripOnly) 0 else 1)
            .append("\twidth=").append(width).append("\theight=").append(height)
            .append("\ttop=").append(loc[1])
            .append("\tinsetBottom=").append(insetBottom).append("\t").append(insetsReport).append('\n')
        for (k in keys) {
            out.append("key\t").append(k.spec.id).append('\t')
                .append(n(ox + k.face.centerX)).append('\t').append(n(oy + k.face.centerY)).append('\t')
                .append(n(ox + k.face.left)).append('\t').append(n(oy + k.face.top)).append('\t')
                .append(n(ox + k.face.right)).append('\t').append(n(oy + k.face.bottom)).append('\n')
        }
        val s = display.session
        if (s != null && s.composing) {
            val area = stripRight - stripLeft
            out.append("strip\tpreedit=").append(s.preedit).append("\tchoosing=").append(if (s.choosing) 1 else 0)
                .append("\thighlight=").append(s.highlight)
                .append("\tscroll=").append(n(stripScroll)).append("\tcontent=").append(n(stripContent))
                .append("\tarea=").append(n(area)).append("\ttextsize=").append(n(candidateSize)).append('\n')
            for (c in cells) {
                val cx = stripLeft + (c.left + c.right) / 2 - stripScroll
                val visible = cx > stripLeft && cx < stripRight
                out.append("row\t").append(c.row).append('\t').append(n(ox + cx)).append('\t')
                    .append(n(oy + stripHeight / 2)).append('\t').append(if (visible) 1 else 0).append('\t')
                    .append(if (c.raw) 1 else 0).append('\t').append(c.text).append('\n')
            }
            val bw = dp(dimens.pageButtonWidth)
            out.append("pagebutton\tprev\t").append(n(ox + pagesLeft + bw / 2)).append('\t')
                .append(n(oy + stripHeight / 2)).append('\t').append(if (s.hasPrevPage) 1 else 0).append('\n')
            out.append("pagebutton\tnext\t").append(n(ox + pagesLeft + bw * 1.5f)).append('\t')
                .append(n(oy + stripHeight / 2)).append('\t').append(if (s.hasNextPage) 1 else 0).append('\n')
        }
        return out.toString()
    }

    private companion object {
        /** Thai with the tallest stack above (ปั๊) and the deepest below (ฎุ), for measuring. */
        const val THAI_EXTENT = "ปั๊ฎุผู้ที่น้ำ"
    }
}
