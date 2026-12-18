package org.saacoop.kunchai

import android.view.KeyCharacterMap
import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * SessionKey.hardware over layouts written out here as Android's key character maps give them:
 * a key code and a meta state in, a character out.
 */
class HardwareKeyTest {
    private val shift = KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
    private val caps = KeyEvent.META_CAPS_LOCK_ON
    private val altGr = KeyEvent.META_ALT_ON or KeyEvent.META_ALT_RIGHT_ON
    private val numLock = KeyEvent.META_NUM_LOCK_ON

    /** The main block's key codes in the order the layout strings below are written. */
    private val block: List<Int> =
        listOf(KeyEvent.KEYCODE_GRAVE) + (KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_9) + KeyEvent.KEYCODE_0 +
            listOf(KeyEvent.KEYCODE_MINUS, KeyEvent.KEYCODE_EQUALS) +
            "QWERTYUIOP".map { letter(it) } +
            listOf(KeyEvent.KEYCODE_LEFT_BRACKET, KeyEvent.KEYCODE_RIGHT_BRACKET, KeyEvent.KEYCODE_BACKSLASH) +
            "ASDFGHJKL".map { letter(it) } +
            listOf(KeyEvent.KEYCODE_SEMICOLON, KeyEvent.KEYCODE_APOSTROPHE) +
            "ZXCVBNM".map { letter(it) } +
            listOf(KeyEvent.KEYCODE_COMMA, KeyEvent.KEYCODE_PERIOD, KeyEvent.KEYCODE_SLASH)

    private fun letter(c: Char) = KeyEvent.KEYCODE_A + (c - 'A')

    /**
     * A layout from its characters without and with Shift, key by key in [block]'s order. Caps
     * Lock turns Shift round on the keys in [capsKeys]; the keypad gives digits with Num Lock;
     * with Alt held a key gives its character in [alt], if it has one.
     */
    private fun layout(
        plain: String,
        shifted: String,
        alt: Map<Int, Char> = emptyMap(),
        capsKeys: (Int) -> Boolean,
    ): KeyChars {
        val base = plain.codePoints().toArray()
        val upper = shifted.codePoints().toArray()
        check(base.size == block.size && upper.size == block.size) { "${base.size} ${upper.size} ${block.size}" }
        return KeyChars { keyCode, meta ->
            val i = block.indexOf(keyCode)
            when {
                keyCode in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 ->
                    if (meta and numLock != 0) '0'.code + (keyCode - KeyEvent.KEYCODE_NUMPAD_0) else 0
                i < 0 -> 0
                meta and KeyEvent.META_ALT_ON != 0 -> alt[keyCode]?.code ?: 0
                else -> {
                    val up = (meta and KeyEvent.META_SHIFT_ON != 0) != (meta and caps != 0 && capsKeys(keyCode))
                    if (up) upper[i] else base[i]
                }
            }
        }
    }

    private val isLetter = { keyCode: Int -> keyCode in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z }

    /**
     * US QWERTY as Android's virtual keyboard has it (Virtual.kcm), which gives characters
     * with Alt too: ç on C and ß on S.
     */
    private val us = layout(
        "`1234567890-=" + "qwertyuiop[]\\" + "asdfghjkl;'" + "zxcvbnm,./",
        "~!@#$%^&*()_+" + "QWERTYUIOP{}|" + "ASDFGHJKL:\"" + "ZXCVBNM<>?",
        alt = mapOf(KeyEvent.KEYCODE_C to 'ç', KeyEvent.KEYCODE_S to 'ß'),
        capsKeys = isLetter,
    )

    /** Thai Kedmanee (TIS 820-2538): what Android gives a keyboard for a Thai input method. */
    private val kedmanee = layout(
        "_ๅ/-ภถุึคตจขช" + "ๆไำพะัีรนยบลฃ" + "ฟหกดเ้่าสวง" + "ผปแอิืทมใฝ",
        "%+๑๒๓๔ู฿๕๖๗๘๙" + "๐\"ฎฑธํ๊ณฯญฐ,ฅ" + "ฤฆฏโฌ็๋ษศซ." + "()ฉฮฺ์?ฒฬฦ",
        capsKeys = { true },
    )

    /**
     * French AZERTY as Android maps it: the layout moves the key codes, so each letter key
     * code gives its own letter wherever the key is, and the digit row gives punctuation.
     */
    private val azerty = layout(
        "²&é\"'(-è_çà)=" + "qwertyuiop^$*" + "asdfghjkl;ù" + "zxcvbnm,:!",
        "²1234567890°+" + "QWERTYUIOP¨£µ" + "ASDFGHJKL.%" + "ZXCVBNM?/§",
        capsKeys = isLetter,
    )

    private val russian = layout(
        "ё1234567890-=" + "йцукенгшщзхъ\\" + "фывапролджэ" + "ячсмитьбю.",
        "Ё!\"№;%:?*()_+" + "ЙЦУКЕНГШЩЗХЪ/" + "ФЫВАПРОЛДЖЭ" + "ЯЧСМИТЬБЮ,",
        capsKeys = isLetter,
    )

    private fun char(c: Char) = SessionKey.char(c.code)

    private fun typed(own: KeyChars, word: String, meta: Int = 0): String =
        word.map { c ->
            val keyCode = if (c.isDigit()) KeyEvent.KEYCODE_0 + (c - '0') else letter(c.uppercaseChar())
            val key = SessionKey.hardware(keyCode, meta, own, us)!!.key
            assertEquals(SessionKey.CHAR, key.code)
            String(Character.toChars(key.codepoint))
        }.joinToString("")

    @Test
    fun aUsLayoutTypesItsOwnCharacters() {
        assertEquals(HardwareKey(char('k'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_K, 0, us, us))
        assertEquals("kon", typed(us, "kon"))
        assertEquals("mai2dai2", typed(us, "mai2dai2"))
        assertEquals(HardwareKey(char('!'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_1, shift, us, us))
    }

    @Test
    fun theLayoutsAreToldApart() {
        assertTrue(SessionKey.isLatin(us))
        assertTrue(SessionKey.isLatin(azerty))
        assertFalse(SessionKey.isLatin(kedmanee))
        assertFalse(SessionKey.isLatin(russian))
        // A keyboard that is gone gives nothing.
        assertFalse(SessionKey.isLatin { _, _ -> 0 })
        // Turkish Q has ı on the I key and is still a Latin layout.
        assertTrue(SessionKey.isLatin { k, m -> if (k == KeyEvent.KEYCODE_I) 'ı'.code else us.at(k, m) })
    }

    @Test
    fun aLayoutIsLatinFromHalfOfItsLetterKeys() {
        // The first [n] letter keys, A onwards, give Latin letters and the others Thai ones.
        fun mixed(n: Int) = KeyChars { k, m -> if (k < KeyEvent.KEYCODE_A + n) us.at(k, m) else kedmanee.at(k, m) }
        assertTrue(SessionKey.isLatin(mixed(13)))
        assertFalse(SessionKey.isLatin(mixed(12)))
        // A layout that only has a few Latin letters is read by position, the others too.
        assertEquals(HardwareKey(char('z'), byPosition = true), SessionKey.hardware(KeyEvent.KEYCODE_Z, 0, mixed(12), us))
        assertEquals(HardwareKey(char('ผ'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_Z, 0, mixed(13), us))
    }

    @Test
    fun aThaiLayoutIsReadByPosition() {
        // What the keys give by themselves, as the app would read them.
        assertEquals('า'.code, kedmanee.at(KeyEvent.KEYCODE_K, 0))
        assertEquals('/'.code, kedmanee.at(KeyEvent.KEYCODE_2, 0))
        assertEquals(HardwareKey(char('k'), byPosition = true), SessionKey.hardware(KeyEvent.KEYCODE_K, 0, kedmanee, us))
        assertEquals("kon", typed(kedmanee, "kon"))
        // The digit keys are digits, so a tone can be typed: the Thai 2 key gives a slash.
        assertEquals("ma4", typed(kedmanee, "ma4"))
        assertEquals("mai2dai2", typed(kedmanee, "mai2dai2"))
        assertEquals("0123456789", typed(kedmanee, "0123456789"))
    }

    @Test
    fun shiftAndCapsLockChooseTheUsCharacterOnAThaiLayout() {
        assertEquals("KON", typed(kedmanee, "kon", shift))
        assertEquals("KON", typed(kedmanee, "kon", caps))
        assertEquals("kon", typed(kedmanee, "kon", shift or caps))
        // Caps Lock leaves a digit key a digit, where Kedmanee would give its shifted character.
        assertEquals("ma4", typed(kedmanee, "ma4", caps).lowercase())
        assertEquals("4", typed(kedmanee, "4", caps))
        assertEquals(HardwareKey(char('!'), byPosition = true), SessionKey.hardware(KeyEvent.KEYCODE_1, shift, kedmanee, us))
    }

    @Test
    fun punctuationOfTheMainBlockIsItsUsCharacterOnAThaiLayout() {
        val wanted = mapOf(
            KeyEvent.KEYCODE_PERIOD to '.', KeyEvent.KEYCODE_COMMA to ',', KeyEvent.KEYCODE_APOSTROPHE to '\'',
            KeyEvent.KEYCODE_SLASH to '/', KeyEvent.KEYCODE_SEMICOLON to ';', KeyEvent.KEYCODE_MINUS to '-',
            KeyEvent.KEYCODE_EQUALS to '=', KeyEvent.KEYCODE_LEFT_BRACKET to '[', KeyEvent.KEYCODE_RIGHT_BRACKET to ']',
            KeyEvent.KEYCODE_BACKSLASH to '\\', KeyEvent.KEYCODE_GRAVE to '`',
        )
        for ((keyCode, c) in wanted) {
            assertEquals(HardwareKey(char(c), byPosition = true), SessionKey.hardware(keyCode, 0, kedmanee, us))
        }
        assertEquals(HardwareKey(char('?'), byPosition = true), SessionKey.hardware(KeyEvent.KEYCODE_SLASH, shift, kedmanee, us))
    }

    @Test
    fun namedKeysAreTheSameOnEveryLayout() {
        val named = mapOf(
            KeyEvent.KEYCODE_SPACE to SessionKey.SPACE, KeyEvent.KEYCODE_ENTER to SessionKey.ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER to SessionKey.ENTER, KeyEvent.KEYCODE_DEL to SessionKey.BACKSPACE,
            KeyEvent.KEYCODE_ESCAPE to SessionKey.ESCAPE, KeyEvent.KEYCODE_TAB to SessionKey.TAB,
            KeyEvent.KEYCODE_DPAD_UP to SessionKey.UP, KeyEvent.KEYCODE_DPAD_DOWN to SessionKey.DOWN,
            KeyEvent.KEYCODE_DPAD_LEFT to SessionKey.LEFT, KeyEvent.KEYCODE_DPAD_RIGHT to SessionKey.RIGHT,
            KeyEvent.KEYCODE_MOVE_HOME to SessionKey.HOME, KeyEvent.KEYCODE_MOVE_END to SessionKey.END,
            KeyEvent.KEYCODE_FORWARD_DEL to SessionKey.DELETE, KeyEvent.KEYCODE_PAGE_UP to SessionKey.PAGE_UP,
            KeyEvent.KEYCODE_PAGE_DOWN to SessionKey.PAGE_DOWN,
        )
        for (own in listOf(us, kedmanee, azerty)) {
            for ((keyCode, key) in named) {
                assertEquals(HardwareKey(key, byPosition = false), SessionKey.hardware(keyCode, 0, own, us))
            }
            assertEquals(SessionKey.SHIFT_ENTER, SessionKey.hardware(KeyEvent.KEYCODE_ENTER, shift, own, us)!!.key)
            assertEquals(SessionKey.SHIFT_TAB, SessionKey.hardware(KeyEvent.KEYCODE_TAB, shift, own, us)!!.key)
        }
    }

    @Test
    fun ctrlLeftAltAndMetaMakeAChordOnEveryLayout() {
        val held = listOf(
            KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON,
            KeyEvent.META_ALT_ON or KeyEvent.META_ALT_LEFT_ON,
            KeyEvent.META_META_ON or KeyEvent.META_META_LEFT_ON,
        )
        for (own in listOf(us, kedmanee)) {
            for (meta in held) {
                assertEquals(HardwareKey(SessionKey.CHORD, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_K, meta, own, us))
                assertEquals(SessionKey.CHORD, SessionKey.hardware(KeyEvent.KEYCODE_SPACE, meta, own, us)!!.key)
            }
        }
    }

    @Test
    fun modifierAndLockKeysAloneNeverReachTheSession() {
        for (keyCode in listOf(
            KeyEvent.KEYCODE_SHIFT_LEFT, KeyEvent.KEYCODE_SHIFT_RIGHT, KeyEvent.KEYCODE_CTRL_LEFT,
            KeyEvent.KEYCODE_CTRL_RIGHT, KeyEvent.KEYCODE_ALT_LEFT, KeyEvent.KEYCODE_ALT_RIGHT,
            KeyEvent.KEYCODE_META_LEFT, KeyEvent.KEYCODE_META_RIGHT, KeyEvent.KEYCODE_SYM,
            KeyEvent.KEYCODE_NUM, KeyEvent.KEYCODE_FUNCTION, KeyEvent.KEYCODE_CAPS_LOCK,
            KeyEvent.KEYCODE_NUM_LOCK, KeyEvent.KEYCODE_SCROLL_LOCK,
        )) {
            assertNull(SessionKey.hardware(keyCode, 0, kedmanee, us))
            assertNull(SessionKey.hardware(keyCode, shift or caps, us, us))
        }
    }

    @Test
    fun altGrAndTheKeypadGoByTheLayoutItself() {
        // AltGr picks the layout's own third character: Kedmanee has none on K.
        assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_K, altGr, kedmanee, us))
        // Nor on C or S, where the US layout has one with Alt (ç, ß): read by position, AltGr
        // on a Thai keyboard would type those.
        assertEquals('ç'.code, us.at(KeyEvent.KEYCODE_C, altGr))
        for (keyCode in listOf(KeyEvent.KEYCODE_C, KeyEvent.KEYCODE_S)) {
            assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(keyCode, altGr, kedmanee, us))
            assertEquals(
                HardwareKey(SessionKey.OTHER, byPosition = false),
                SessionKey.hardware(keyCode, altGr or shift, kedmanee, us),
            )
        }
        // On the US layout itself AltGr gives what that layout has there.
        assertEquals(HardwareKey(char('ç'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_C, altGr, us, us))
        // The keypad is no part of the main block: a digit with Num Lock, else no character.
        assertEquals(
            HardwareKey(char('2'), byPosition = false),
            SessionKey.hardware(KeyEvent.KEYCODE_NUMPAD_2, numLock, kedmanee, us),
        )
        assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_NUMPAD_2, 0, kedmanee, us))
        // A key with no character at all.
        assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_F5, 0, kedmanee, us))
    }

    @Test
    fun aLatinLayoutIsReadAsItsUserMeansIt() {
        // AZERTY: the key in QWERTY's Q place carries the key code A, and the digit row gives
        // punctuation without Shift. Read by position, A would be q and & would be 1.
        assertEquals(HardwareKey(char('a'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_A, 0, azerty, us))
        assertEquals(HardwareKey(char('&'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_1, 0, azerty, us))
        assertEquals(HardwareKey(char('1'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_1, shift, azerty, us))
        assertEquals(HardwareKey(char('é'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_2, 0, azerty, us))
        assertEquals(HardwareKey(char('m'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_M, 0, azerty, us))
    }

    @Test
    fun aDeadKeyOfALatinLayoutTypesNothing() {
        val dead = KeyChars { k, m ->
            if (k == KeyEvent.KEYCODE_LEFT_BRACKET) KeyCharacterMap.COMBINING_ACCENT or '^'.code else azerty.at(k, m)
        }
        assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_LEFT_BRACKET, 0, dead, us))
    }

    @Test
    fun anotherScriptsLayoutIsReadByPositionToo() {
        assertEquals("kon", typed(russian, "kon"))
        assertEquals(HardwareKey(char('k'), byPosition = true), SessionKey.hardware(KeyEvent.KEYCODE_K, 0, russian, us))
    }

    // ---- What the service does with the key ([SessionKey.route]) ------------------------------

    private fun routed(keyCode: Int, own: KeyChars, composes: Boolean, keyEvents: Boolean = false, meta: Int = 0) =
        SessionKey.route(SessionKey.hardware(keyCode, meta, own, us), composes, keyEvents)

    @Test
    fun whereTheFieldComposesEveryKeyGoesToTheSession() {
        // A key of the keyboard's own layout is passed on when the session does not take it.
        assertEquals(HardwareStep.ToSession(char('k'), typed = 0), routed(KeyEvent.KEYCODE_K, us, composes = true))
        assertEquals(HardwareStep.ToSession(SessionKey.SPACE, typed = 0), routed(KeyEvent.KEYCODE_SPACE, kedmanee, composes = true))
        // A key read by position is typed by the service then: the app would read it as Thai.
        assertEquals(HardwareStep.ToSession(char('k'), typed = 'k'.code), routed(KeyEvent.KEYCODE_K, kedmanee, composes = true))
        assertEquals(HardwareStep.ToSession(char('.'), typed = '.'.code), routed(KeyEvent.KEYCODE_PERIOD, kedmanee, composes = true))
    }

    @Test
    fun whereNothingComposesAThaiLayoutStillTypesLatin() {
        // Plain Latin, a password, a number: the keys of the main block are typed by position.
        assertEquals(HardwareStep.Type('k'.code), routed(KeyEvent.KEYCODE_K, kedmanee, composes = false))
        assertEquals(HardwareStep.Type('K'.code), routed(KeyEvent.KEYCODE_K, kedmanee, composes = false, meta = shift))
        // The Thai digit row has no digits: its 1 key gives ๅ.
        assertEquals('ๅ'.code, kedmanee.at(KeyEvent.KEYCODE_1, 0))
        assertEquals(HardwareStep.Type('1'.code), routed(KeyEvent.KEYCODE_1, kedmanee, composes = false))
        assertEquals(HardwareStep.Type('/'.code), routed(KeyEvent.KEYCODE_SLASH, kedmanee, composes = false))
        assertEquals(HardwareStep.Type('k'.code), routed(KeyEvent.KEYCODE_K, russian, composes = false))
        // Every other key is the app's: named keys, chords, the keypad, AltGr.
        for (keyCode in listOf(KeyEvent.KEYCODE_SPACE, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_DEL, KeyEvent.KEYCODE_TAB, KeyEvent.KEYCODE_F5)) {
            assertEquals(HardwareStep.PassOn, routed(keyCode, kedmanee, composes = false))
        }
        assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_V, kedmanee, composes = false, meta = KeyEvent.META_CTRL_ON))
        assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_NUMPAD_2, kedmanee, composes = false, meta = numLock))
        assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_C, kedmanee, composes = false, meta = altGr))
    }

    @Test
    fun whereNothingComposesALatinLayoutsKeysAreTheApps() {
        for (own in listOf(us, azerty)) {
            assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_K, own, composes = false))
            assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_1, own, composes = false))
        }
    }

    @Test
    fun anEditorThatTakesKeyEventsGetsEveryKeyAsItIs() {
        for (composes in listOf(true, false)) {
            assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_K, kedmanee, composes, keyEvents = true))
            assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_K, us, composes, keyEvents = true))
        }
    }

    @Test
    fun aModifierAloneIsTheApps() {
        assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_SHIFT_LEFT, kedmanee, composes = true))
        assertEquals(HardwareStep.PassOn, routed(KeyEvent.KEYCODE_CAPS_LOCK, kedmanee, composes = false))
    }

    // ---- Key-up follows key-down ([TakenKeys]) -------------------------------------------------

    @Test
    fun theKeyUpOfATakenKeyDownIsTakenOnce() {
        val keys = TakenKeys()
        keys.down(KeyEvent.KEYCODE_ENTER, taken = true)
        // Whatever happens in between (the app restarts input, another field takes focus).
        keys.down(KeyEvent.KEYCODE_K, taken = true)
        assertTrue(keys.up(KeyEvent.KEYCODE_ENTER))
        assertTrue(keys.up(KeyEvent.KEYCODE_K))
        assertFalse(keys.up(KeyEvent.KEYCODE_ENTER))
    }

    @Test
    fun theKeyUpOfAKeyDownPassedOnIsPassedOn() {
        val keys = TakenKeys()
        keys.down(KeyEvent.KEYCODE_ENTER, taken = false)
        assertFalse(keys.up(KeyEvent.KEYCODE_ENTER))
        // A key held and repeating is one key: taken while it composes.
        keys.down(KeyEvent.KEYCODE_A, taken = true)
        keys.down(KeyEvent.KEYCODE_A, taken = true)
        assertTrue(keys.up(KeyEvent.KEYCODE_A))
        assertFalse(keys.up(KeyEvent.KEYCODE_A))
    }

    @Test
    fun aKeyUpThatNeverCameDoesNotTakeALaterOne() {
        val keys = TakenKeys()
        // Enter committed a row, and the keyboard went away before the key came up.
        keys.down(KeyEvent.KEYCODE_ENTER, taken = true)
        // Later, with no buffer, Enter is the app's: both halves.
        keys.down(KeyEvent.KEYCODE_ENTER, taken = false)
        assertFalse(keys.up(KeyEvent.KEYCODE_ENTER))
    }

    @Test
    fun withNoUsLayoutKnownTheKeyIsTheLayoutsOwn() {
        assertEquals(HardwareKey(char('า'), byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_K, 0, kedmanee, null))
        assertEquals(HardwareKey(SessionKey.OTHER, byPosition = false), SessionKey.hardware(KeyEvent.KEYCODE_K, 0, { _, _ -> 0 }, null))
    }
}
