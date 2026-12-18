package org.saacoop.kunchai

import android.text.InputType
import android.view.inputmethod.EditorInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FieldTest {
    private val text = InputType.TYPE_CLASS_TEXT

    @Test
    fun plainTextComposesAndLearns() {
        val f = Field.of(text, EditorInfo.IME_ACTION_DONE)
        assertFalse(f.plain)
        assertFalse(f.startsLatin)
        assertTrue(f.learns)
        assertEquals(EditorInfo.IME_ACTION_DONE, f.enterAction)
        assertEquals(KeyPage.LETTERS, f.startPage)
    }

    @Test
    fun passwordsAreTypedPlainAndTeachNothing() {
        for (v in listOf(
            text or InputType.TYPE_TEXT_VARIATION_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
            InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD,
        )) {
            val f = Field.of(v, 0)
            assertTrue(f.plain)
            assertFalse(f.learns)
        }
    }

    @Test
    fun numbersAndPhonesArePlainAndOpenOnTheSymbols() {
        for (c in listOf(InputType.TYPE_CLASS_NUMBER, InputType.TYPE_CLASS_PHONE, InputType.TYPE_CLASS_DATETIME)) {
            val f = Field.of(c, 0)
            assertTrue(f.plain)
            assertEquals(KeyPage.SYMBOLS, f.startPage)
        }
    }

    @Test
    fun noPersonalizedLearningComposesButTeachesNothing() {
        val f = Field.of(text, EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING)
        assertFalse(f.plain)
        assertFalse(f.learns)
    }

    @Test
    fun urlAndEmailStartInLatinWithTheirOwnKey() {
        val url = Field.of(text or InputType.TYPE_TEXT_VARIATION_URI, EditorInfo.IME_ACTION_GO)
        assertTrue(url.startsLatin)
        assertEquals(CommaKey.SLASH, url.comma)
        val email = Field.of(text or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, 0)
        assertTrue(email.startsLatin)
        assertEquals(CommaKey.AT, email.comma)
    }

    @Test
    fun enterIsANewLineInMultiLineFieldsAndWhenTheEditorSaysSo() {
        assertEquals(EditorInfo.IME_ACTION_NONE, Field.of(text or InputType.TYPE_TEXT_FLAG_MULTI_LINE, EditorInfo.IME_ACTION_SEND).enterAction)
        assertEquals(EditorInfo.IME_ACTION_NONE, Field.of(text, EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_ENTER_ACTION).enterAction)
        assertEquals(EditorInfo.IME_ACTION_SEARCH, Field.of(text, EditorInfo.IME_ACTION_SEARCH).enterAction)
        assertTrue(Field.of(text or InputType.TYPE_TEXT_FLAG_MULTI_LINE, 0).multiLine)
    }

    @Test
    fun anEditorWithNoTextModelTakesKeyEvents() {
        val f = Field.of(InputType.TYPE_NULL, 0)
        assertTrue(f.plain)
        assertTrue(f.keyEventsOnly)
    }
}
