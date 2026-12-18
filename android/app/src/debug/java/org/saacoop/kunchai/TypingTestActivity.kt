// Debug builds only: one field of each kind for the emulator tests, and a broadcast that says
// what each holds. `am broadcast -a org.saacoop.kunchai.debug.FIELDS -p <app>` answers with one
// line per field: `field name focused composingStart,composingEnd selStart,selEnd actions text`,
// tab-separated, the text with \ and newlines escaped. Extras: `focus <name>` focuses a field and
// shows the keyboard; `clear true` empties every field; `uncompose <name>` drops the field's
// composing region as an app would (clearComposingText in a batch edit; its text stays); `select <n>` puts the focused field's
// cursor at n, as a tap in the text would; `restart <name>` restarts input in the field, as an
// app does when it changes the text itself.
package org.saacoop.kunchai

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Bundle
import android.text.InputType
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.core.content.ContextCompat

class TypingTestActivity : Activity() {
    private val fields = LinkedHashMap<String, EditText>()
    private val actions = HashMap<String, Int>()
    private var receiver: BroadcastReceiver? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val text = InputType.TYPE_CLASS_TEXT
        add(column, "plain", text, EditorInfo.IME_ACTION_DONE)
        add(column, "multi", text or InputType.TYPE_TEXT_FLAG_MULTI_LINE, EditorInfo.IME_ACTION_NONE)
        add(column, "search", text, EditorInfo.IME_ACTION_SEARCH)
        add(column, "password", text or InputType.TYPE_TEXT_VARIATION_PASSWORD, EditorInfo.IME_ACTION_DONE)
        add(column, "number", InputType.TYPE_CLASS_NUMBER, EditorInfo.IME_ACTION_DONE)
        add(column, "nolearn", text, EditorInfo.IME_ACTION_DONE or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING)
        add(column, "url", text or InputType.TYPE_TEXT_VARIATION_URI, EditorInfo.IME_ACTION_GO)
        setContentView(ScrollView(this).apply { fitsSystemWindows = true; addView(column) })
        fields.getValue("plain").requestFocus()

        val r = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                if (intent.getBooleanExtra("clear", false)) {
                    for (f in fields.values) f.setText("")
                    actions.clear()
                }
                intent.getStringExtra("uncompose")?.let { name ->
                    // As TextView.clearComposingText does, inside a batch edit so the editor
                    // reports the change to the input method when the batch ends.
                    fields[name]?.let {
                        it.beginBatchEdit()
                        it.clearComposingText()
                        it.endBatchEdit()
                    }
                }
                intent.getStringExtra("restart")?.let { name ->
                    fields[name]?.let { (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).restartInput(it) }
                }
                if (intent.hasExtra("select")) {
                    val at = intent.getIntExtra("select", 0)
                    fields.values.firstOrNull { it.hasFocus() }?.let { f -> f.setSelection(at.coerceIn(0, f.text.length)) }
                }
                intent.getStringExtra("focus")?.let { name ->
                    fields[name]?.let { f ->
                        f.requestFocus()
                        f.setSelection(f.text.length)
                        (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).showSoftInput(f, 0)
                    }
                }
                resultData = describe()
            }
        }
        ContextCompat.registerReceiver(
            this, r, IntentFilter("org.saacoop.kunchai.debug.FIELDS"), "android.permission.DUMP", null,
            ContextCompat.RECEIVER_EXPORTED,
        )
        receiver = r
    }

    override fun onDestroy() {
        receiver?.let { unregisterReceiver(it) }
        super.onDestroy()
    }

    private fun add(column: LinearLayout, name: String, inputType: Int, imeOptions: Int) {
        val f = EditText(this)
        // Single line first: it would replace a password field's transformation afterwards.
        if (inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE != 0) f.minLines = 2 else f.isSingleLine = true
        f.inputType = inputType
        f.imeOptions = imeOptions
        f.hint = name
        f.tag = name
        // A fixed id, so the text survives the activity being made again (a rotation while it
        // was in the background), as an app's fields do.
        f.id = FIRST_ID + fields.size
        f.setOnEditorActionListener { _, _, _ ->
            actions[name] = (actions[name] ?: 0) + 1
            true
        }
        column.addView(f, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        fields[name] = f
    }

    private companion object {
        const val FIRST_ID = 0x7f0f0001
    }

    private fun describe(): String {
        val out = StringBuilder()
        for ((name, f) in fields) {
            val t = f.text
            val escaped = t.toString().replace("\\", "\\\\").replace("\n", "\\n")
            out.append("field\t").append(name).append('\t').append(if (f.hasFocus()) 1 else 0).append('\t')
                .append(BaseInputConnection.getComposingSpanStart(t)).append(',')
                .append(BaseInputConnection.getComposingSpanEnd(t)).append('\t')
                .append(f.selectionStart).append(',').append(f.selectionEnd).append('\t')
                .append(actions[name] ?: 0).append('\t').append(escaped).append('\n')
        }
        return out.toString()
    }
}
