// The only door to the native library (libkunchai_jni.so over crates/ffi/include/kunchai.h).
// Everything that decides what a key does lives in the Rust session; this file only carries
// keys in and the session's state out. See docs/spec.md, "Android shell".
package org.saacoop.kunchai

import android.view.KeyEvent
import java.io.File

/** A use of a closed engine or session, or a call from a thread other than the engine's. */
class KunchaiStateException(message: String) : IllegalStateException(message)

/**
 * A key as kunchai_session_key takes it: a code of kunchai.h (KUNCHAI_KEY_*) and, for [CHAR],
 * the character's code point. Every key the keyboard or a hardware keyboard sends is made
 * here, so the mapping lives in one place.
 */
class SessionKey private constructor(val code: Int, val codepoint: Int) {
    override fun equals(other: Any?) =
        other is SessionKey && other.code == code && other.codepoint == codepoint

    override fun hashCode() = code * 31 + codepoint

    override fun toString() =
        if (code == CHAR) "Char(U+${Integer.toHexString(codepoint)})" else "Key($code)"

    companion object {
        // kunchai.h's KUNCHAI_KEY_*; checked against the library when it loads.
        const val CHAR = 0
        private const val SPACE_CODE = 1
        private const val ENTER_CODE = 2
        private const val SHIFT_ENTER_CODE = 3
        private const val BACKSPACE_CODE = 4
        private const val ESCAPE_CODE = 5
        private const val TAB_CODE = 6
        private const val SHIFT_TAB_CODE = 7
        private const val UP_CODE = 8
        private const val DOWN_CODE = 9
        private const val LEFT_CODE = 10
        private const val RIGHT_CODE = 11
        private const val HOME_CODE = 12
        private const val END_CODE = 13
        private const val DELETE_CODE = 14
        private const val PAGE_UP_CODE = 15
        private const val PAGE_DOWN_CODE = 16
        private const val CHORD_CODE = 17
        private const val OTHER_CODE = 18

        /** The codes in kunchai.h's order, for the check at load. */
        internal val CODES = intArrayOf(
            CHAR, SPACE_CODE, ENTER_CODE, SHIFT_ENTER_CODE, BACKSPACE_CODE, ESCAPE_CODE,
            TAB_CODE, SHIFT_TAB_CODE, UP_CODE, DOWN_CODE, LEFT_CODE, RIGHT_CODE, HOME_CODE,
            END_CODE, DELETE_CODE, PAGE_UP_CODE, PAGE_DOWN_CODE, CHORD_CODE, OTHER_CODE,
        )

        /** Rows on one page: kunchai.h's KUNCHAI_PAGE_SIZE. */
        const val PAGE_SIZE = 6

        val SPACE = SessionKey(SPACE_CODE, 0)
        val ENTER = SessionKey(ENTER_CODE, 0)
        val SHIFT_ENTER = SessionKey(SHIFT_ENTER_CODE, 0)
        val BACKSPACE = SessionKey(BACKSPACE_CODE, 0)
        val ESCAPE = SessionKey(ESCAPE_CODE, 0)
        val TAB = SessionKey(TAB_CODE, 0)
        val SHIFT_TAB = SessionKey(SHIFT_TAB_CODE, 0)
        val UP = SessionKey(UP_CODE, 0)
        val DOWN = SessionKey(DOWN_CODE, 0)
        val LEFT = SessionKey(LEFT_CODE, 0)
        val RIGHT = SessionKey(RIGHT_CODE, 0)
        val HOME = SessionKey(HOME_CODE, 0)
        val END = SessionKey(END_CODE, 0)
        val DELETE = SessionKey(DELETE_CODE, 0)
        val PAGE_UP = SessionKey(PAGE_UP_CODE, 0)
        val PAGE_DOWN = SessionKey(PAGE_DOWN_CODE, 0)
        val CHORD = SessionKey(CHORD_CODE, 0)
        val OTHER = SessionKey(OTHER_CODE, 0)

        /**
         * A character typed on the soft keyboard: [CHAR] when it is printable, as fcitx5's
         * addon decides (not a C0 or C1 control, not DEL), otherwise [OTHER].
         */
        fun char(codepoint: Int): SessionKey {
            val printable = codepoint >= 0x20 && codepoint != 0x7f &&
                codepoint !in 0x80 until 0xa0 && Character.isValidCodePoint(codepoint)
            return if (printable) SessionKey(CHAR, codepoint) else OTHER
        }

        /**
         * The session key for a key pressed on a hardware keyboard, mapped as fcitx5/kunchai.cpp
         * maps fcitx keys; null for a modifier key alone, which the session never sees.
         * Ctrl, Alt (left) and Meta make a chord; Shift, Caps Lock and AltGr (right Alt) only
         * choose the character.
         */
        fun fromKeyEvent(event: KeyEvent): SessionKey? {
            val keyCode = event.keyCode
            if (KeyEvent.isModifierKey(keyCode)) return null
            val chord = event.isCtrlPressed || event.isMetaPressed ||
                (event.metaState and KeyEvent.META_ALT_LEFT_ON) != 0
            if (chord) return CHORD
            val shift = event.isShiftPressed
            when (keyCode) {
                KeyEvent.KEYCODE_SPACE -> return SPACE
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER ->
                    return if (shift) SHIFT_ENTER else ENTER
                KeyEvent.KEYCODE_DEL -> return BACKSPACE
                KeyEvent.KEYCODE_ESCAPE -> return ESCAPE
                KeyEvent.KEYCODE_TAB -> return if (shift) SHIFT_TAB else TAB
                KeyEvent.KEYCODE_DPAD_UP -> return UP
                KeyEvent.KEYCODE_DPAD_DOWN -> return DOWN
                KeyEvent.KEYCODE_DPAD_LEFT -> return LEFT
                KeyEvent.KEYCODE_DPAD_RIGHT -> return RIGHT
                KeyEvent.KEYCODE_MOVE_HOME -> return HOME
                KeyEvent.KEYCODE_MOVE_END -> return END
                KeyEvent.KEYCODE_FORWARD_DEL -> return DELETE
                KeyEvent.KEYCODE_PAGE_UP -> return PAGE_UP
                KeyEvent.KEYCODE_PAGE_DOWN -> return PAGE_DOWN
            }
            val c = event.getUnicodeChar(event.metaState)
            if (c == 0 || (c and android.view.KeyCharacterMap.COMBINING_ACCENT) != 0) return OTHER
            return char(c)
        }
    }
}

/** One row of the candidate strip: its text, and whether it commits the Latin as typed. */
data class SessionRow(val text: String, val isRaw: Boolean)

/**
 * What a session call did and what the session shows afterwards, read from the session at
 * once. Kotlin keeps none of it as state: the next call gives the next view.
 */
data class SessionView(
    /** Whether the key was consumed; when not, the key goes on to the editor after [commit]. */
    val consumed: Boolean,
    /** Text to commit, before anything else; empty when none. */
    val commit: String,
    val composing: Boolean,
    /** The Latin as typed, tone digits included; empty when not composing. */
    val preedit: String,
    /** The current page of candidates, in the session's order. */
    val rows: List<SessionRow>,
    /** The highlighted row of [rows]; 0 when there are none. */
    val highlight: Int,
    val hasPrevPage: Boolean,
    val hasNextPage: Boolean,
    /** True while the digits 1 to 6 pick rows; show row numbers only then. */
    val choosing: Boolean,
    /** True once a panic in the core disabled this session: it composes nothing. */
    val dead: Boolean,
)

/**
 * The engine: the lexicon and the user's memory, shared by every session. Made once, used from
 * the thread that opened it, and closed deterministically ([close] saves memory and frees it).
 */
class KunchaiEngine private constructor(
    private var handle: Long,
    /** Why the lexicon could not be loaded; empty if it loaded. */
    val lexiconError: String,
    /** Which lexicon was loaded, its word count and load time; empty if none. */
    val lexiconInfo: String,
    /** Why memory.tsv could not be used as it was; empty if it could. */
    val memoryError: String,
) : AutoCloseable {
    private val owner: Thread = Thread.currentThread()
    private val sessions = LinkedHashSet<KunchaiSession>()

    val isClosed: Boolean get() = handle == 0L

    /**
     * Writes memory.tsv if the engine learned something since the last save. Returns why a
     * save failed, the first time that failure happens; otherwise an empty string.
     */
    fun saveMemory(): String {
        val h = live()
        if (Native.engineSaveMemory(h)) return ""
        return utf8(Native.engineSaveError(h))
    }

    /** A new session (one per text field, or one reset between fields). */
    fun newSession(): KunchaiSession {
        live()
        val s = Native.sessionNew()
        check(s != 0L) { "kunchai: the session could not be made" }
        return KunchaiSession(this, s).also { sessions.add(it) }
    }

    /** Frees every session still open, then saves memory and frees the engine. Repeatable. */
    override fun close() {
        if (handle == 0L) return
        onOwner()
        for (s in sessions.toList()) s.close()
        val h = handle
        handle = 0L
        Native.engineFree(h)
    }

    internal fun live(): Long {
        if (handle == 0L) throw KunchaiStateException("kunchai: the engine is closed")
        onOwner()
        return handle
    }

    internal fun forget(session: KunchaiSession) {
        sessions.remove(session)
    }

    internal fun onOwner() {
        if (Thread.currentThread() !== owner) {
            throw KunchaiStateException(
                "kunchai: called from ${Thread.currentThread().name}; the engine belongs to ${owner.name}",
            )
        }
    }

    companion object {
        /**
         * Opens the engine on the lexicon at [lexicon], keeping the user's memory in
         * [dataDir]/kunchai/memory.tsv. A lexicon that cannot be loaded is not an exception:
         * the engine then offers only the raw Latin and [lexiconError] says why.
         */
        fun open(lexicon: File, dataDir: File): KunchaiEngine {
            val h = Native.engineNew(pathBytes(lexicon), pathBytes(dataDir))
            check(h != 0L) { "kunchai: the engine could not be made" }
            return KunchaiEngine(
                h,
                lexiconError = utf8(Native.engineLexiconError(h)),
                lexiconInfo = utf8(Native.engineLexiconInfo(h)),
                memoryError = utf8(Native.engineMemoryError(h)),
            )
        }

        private fun pathBytes(file: File): ByteArray {
            val path = file.path
            require(path.isNotEmpty() && '\u0000' !in path) { "kunchai: not a usable path: $path" }
            return path.toByteArray(Charsets.UTF_8)
        }
    }
}

/**
 * One composition: keys in, [SessionView] out. Owned by its engine's thread; closing the
 * engine closes it.
 */
class KunchaiSession internal constructor(
    private val engine: KunchaiEngine,
    private var handle: Long,
) : AutoCloseable {
    val isClosed: Boolean get() = handle == 0L

    /** Applies one key. */
    fun key(key: SessionKey): SessionView {
        val (s, e) = live()
        val consumed = Native.sessionKey(s, e, key.code, key.codepoint)
        return read(s, consumed)
    }

    /**
     * Commits row [row] of the current page, as a tap on it. The view's `consumed` says
     * whether something was committed.
     */
    fun select(row: Int): SessionView {
        val (s, e) = live()
        val committed = row >= 0 && Native.sessionSelect(s, e, row)
        return read(s, committed)
    }

    /** Discards the buffer and the left context; commits nothing. */
    fun reset(): SessionView {
        val (s, _) = live()
        Native.sessionReset(s)
        return read(s, false)
    }

    /** What the session shows now; the commit is the last call's. */
    fun view(): SessionView {
        val (s, _) = live()
        return read(s, false)
    }

    /** Whether picks in this session teach the engine; on for a new session. */
    fun setLearning(learning: Boolean) {
        val (s, _) = live()
        Native.sessionSetLearning(s, learning)
    }

    /** Frees the session. Repeatable; a closed engine has closed it already. */
    override fun close() {
        if (handle == 0L) return
        engine.onOwner()
        val h = handle
        handle = 0L
        engine.forget(this)
        Native.sessionFree(h)
    }

    private fun live(): Pair<Long, Long> {
        if (handle == 0L) throw KunchaiStateException("kunchai: the session is closed")
        return handle to engine.live()
    }

    private fun read(s: Long, consumed: Boolean): SessionView {
        val composing = Native.sessionIsComposing(s)
        val count = Native.sessionRowCount(s)
        return SessionView(
            consumed = consumed,
            commit = utf8(Native.sessionCommit(s)),
            composing = composing,
            preedit = utf8(Native.sessionPreedit(s)),
            rows = List(count) { SessionRow(utf8(Native.sessionRowText(s, it)), Native.sessionRowIsRaw(s, it)) },
            highlight = Native.sessionHighlight(s),
            hasPrevPage = Native.sessionHasPrevPage(s),
            hasNextPage = Native.sessionHasNextPage(s),
            choosing = Native.sessionIsChoosing(s),
            dead = Native.sessionIsDead(s),
        )
    }
}

private fun utf8(bytes: ByteArray): String = String(bytes, Charsets.UTF_8)

/** The JNI functions of kunchai_jni.cpp, one per function of kunchai.h. Used only above. */
internal object Native {
    init {
        System.loadLibrary("kunchai_jni")
        val why = utf8(mismatch(SessionKey.CODES, SessionKey.PAGE_SIZE))
        if (why.isNotEmpty()) throw UnsatisfiedLinkError("kunchai: $why")
    }

    /** Empty when the library, kunchai.h and the constants above agree; else why not. */
    external fun mismatch(keyCodes: IntArray, pageSize: Int): ByteArray

    external fun engineNew(lexicon: ByteArray, dataDir: ByteArray): Long
    external fun engineFree(engine: Long)
    external fun engineLexiconError(engine: Long): ByteArray
    external fun engineLexiconInfo(engine: Long): ByteArray
    external fun engineMemoryError(engine: Long): ByteArray
    external fun engineSaveMemory(engine: Long): Boolean
    external fun engineSaveError(engine: Long): ByteArray

    external fun sessionNew(): Long
    external fun sessionFree(session: Long)
    external fun sessionKey(session: Long, engine: Long, key: Int, codepoint: Int): Boolean
    external fun sessionSelect(session: Long, engine: Long, row: Int): Boolean
    external fun sessionReset(session: Long)
    external fun sessionSetLearning(session: Long, learning: Boolean)
    external fun sessionIsDead(session: Long): Boolean
    external fun sessionCommit(session: Long): ByteArray
    external fun sessionIsComposing(session: Long): Boolean
    external fun sessionPreedit(session: Long): ByteArray
    external fun sessionRowCount(session: Long): Int
    external fun sessionRowText(session: Long, row: Int): ByteArray
    external fun sessionRowIsRaw(session: Long, row: Int): Boolean
    external fun sessionHighlight(session: Long): Int
    external fun sessionHasPrevPage(session: Long): Boolean
    external fun sessionHasNextPage(session: Long): Boolean
    external fun sessionIsChoosing(session: Long): Boolean
}
