// What kind of text field the keyboard is typing into, read from the editor's EditorInfo.
// Pure Kotlin over the two ints, so the unit tests run it on the JVM.
package org.saacoop.kunchai

import android.text.InputType
import android.view.inputmethod.EditorInfo

/**
 * A text field as the keyboard treats it.
 *
 * [plain]: every key types its character straight into the field and the session is never
 * used (password, number, phone and date fields, and editors with no text model).
 * [startsLatin]: kunchai starts in plain Latin here (URL and email fields); the mode key
 * still switches. [learns]: picks made here may teach the engine.
 */
data class Field(
    val plain: Boolean,
    val startsLatin: Boolean,
    val learns: Boolean,
    val multiLine: Boolean,
    /** The editor's action for Enter (EditorInfo.IME_ACTION_*), or IME_ACTION_NONE for a newline. */
    val enterAction: Int,
    val comma: CommaKey,
    /** Number, phone and date fields open on the symbols page. */
    val startPage: KeyPage,
    /** TYPE_NULL: the editor takes key events, not text. */
    val keyEventsOnly: Boolean,
) {
    companion object {
        /** No field yet. */
        val NONE = of(InputType.TYPE_NULL, EditorInfo.IME_NULL)

        fun of(inputType: Int, imeOptions: Int): Field {
            val cls = inputType and InputType.TYPE_MASK_CLASS
            val variation = inputType and InputType.TYPE_MASK_VARIATION
            val password = when (cls) {
                InputType.TYPE_CLASS_TEXT -> variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                    variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD ||
                    variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
                InputType.TYPE_CLASS_NUMBER -> variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD
                else -> false
            }
            val text = cls == InputType.TYPE_CLASS_TEXT
            val url = text && variation == InputType.TYPE_TEXT_VARIATION_URI
            val email = text && (
                variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS ||
                    variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS
                )
            val multiLine = text && (inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0
            val action = imeOptions and EditorInfo.IME_MASK_ACTION
            val noEnterAction = (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0
            val noLearning = (imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0
            val numeric = cls == InputType.TYPE_CLASS_NUMBER || cls == InputType.TYPE_CLASS_PHONE ||
                cls == InputType.TYPE_CLASS_DATETIME
            val plain = !text || password
            return Field(
                plain = plain,
                startsLatin = url || email,
                learns = !plain && !noLearning,
                multiLine = multiLine,
                enterAction = when {
                    noEnterAction || multiLine -> EditorInfo.IME_ACTION_NONE
                    action == EditorInfo.IME_ACTION_UNSPECIFIED -> EditorInfo.IME_ACTION_NONE
                    else -> action
                },
                comma = when {
                    url -> CommaKey.SLASH
                    email -> CommaKey.AT
                    else -> CommaKey.COMMA
                },
                startPage = if (numeric) KeyPage.SYMBOLS else KeyPage.LETTERS,
                keyEventsOnly = cls == InputType.TYPE_NULL,
            )
        }
    }
}
