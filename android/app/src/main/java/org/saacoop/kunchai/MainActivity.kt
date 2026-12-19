package org.saacoop.kunchai

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

/**
 * The setup screen: turn kunchai on, choose it, try it; how to type; the word list's
 * attribution and the licences. It is also the keyboard's settings entry (res/xml/method.xml).
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val dark = isSystemInDarkTheme()
            MaterialTheme(colorScheme = if (dark) darkColorScheme(primary = Color(0xFF7DB2E3)) else lightColorScheme(primary = Color(0xFF1F4E79))) {
                Scaffold { padding -> Setup(Modifier.padding(padding)) }
            }
        }
    }
}

/** Whether kunchai is switched on in the system's list, and whether it is the keyboard in use. */
private data class ImeStatus(val enabled: Boolean, val current: Boolean)

private fun imeStatus(context: Context): ImeStatus {
    val ours = ComponentName(context, KunchaiIme::class.java)
    val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
    val enabled = imm.enabledInputMethodList.any { it.component == ours }
    val current = Settings.Secure.getString(context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)
        ?.let { ComponentName.unflattenFromString(it) } == ours
    return ImeStatus(enabled, current)
}

/** What the APK carries beside the code: the engine's report on the word list, and the texts. */
private data class DataTexts(val lexicon: String, val attribution: String, val dataLicence: String, val codeLicence: String)

@Composable
private fun Setup(modifier: Modifier) {
    val context = LocalContext.current
    var status by remember { mutableStateOf(imeStatus(context)) }
    // Read again when the screen comes back from the settings, and when the picker closes
    // (the window gets its focus back).
    var refresh by remember { mutableIntStateOf(0) }
    LifecycleResumeEffect(Unit) {
        refresh++
        onPauseOrDispose { }
    }
    val focused = LocalWindowInfo.current.isWindowFocused
    LaunchedEffect(refresh, focused) { status = imeStatus(context) }

    Column(
        modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(Modifier.widthIn(max = 640.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineLarge)
            Text(stringResource(R.string.setup_tagline), style = MaterialTheme.typography.titleMedium)

            Step(
                title = stringResource(R.string.step1_title),
                text = stringResource(R.string.step1_text),
                done = status.enabled,
                state = stringResource(if (status.enabled) R.string.status_on else R.string.status_off),
            ) {
                StepButton(stringResource(R.string.step1_button), primary = !status.enabled) {
                    context.startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
                }
            }
            Step(
                title = stringResource(R.string.step2_title),
                text = stringResource(R.string.step2_text),
                done = status.current,
                state = stringResource(if (status.current) R.string.status_current else R.string.status_not_current),
            ) {
                StepButton(stringResource(R.string.step2_button), primary = status.enabled && !status.current, enabled = status.enabled) {
                    (context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).showInputMethodPicker()
                }
            }
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.step3_title), style = MaterialTheme.typography.titleMedium)
                    var tried by rememberSaveable { mutableStateOf("") }
                    OutlinedTextField(
                        value = tried,
                        onValueChange = { tried = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = { Text(stringResource(R.string.step3_hint)) },
                        textStyle = MaterialTheme.typography.titleLarge,
                    )
                }
            }

            Text(stringResource(R.string.howto_title), style = MaterialTheme.typography.titleLarge)
            for (id in listOf(R.string.howto_spell, R.string.howto_complete, R.string.howto_tone, R.string.howto_pick, R.string.howto_keys, R.string.howto_learn)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("•", style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(id), style = MaterialTheme.typography.bodyLarge)
                }
            }

            DataSection()
        }
    }
}

@Composable
private fun Step(title: String, text: String, done: Boolean, state: String, action: @Composable () -> Unit) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                Surface(
                    color = if (done) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant,
                    contentColor = if (done) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurfaceVariant,
                    shape = MaterialTheme.shapes.small,
                ) {
                    Text((if (done) "✓ " else "") + state, Modifier.padding(horizontal = 10.dp, vertical = 4.dp), style = MaterialTheme.typography.labelLarge)
                }
            }
            Text(text, style = MaterialTheme.typography.bodyMedium)
            action()
        }
    }
}

@Composable
private fun StepButton(label: String, primary: Boolean, enabled: Boolean = true, onClick: () -> Unit) {
    if (primary) {
        Button(onClick = onClick, enabled = enabled) { Text(label) }
    } else {
        OutlinedButton(onClick = onClick, enabled = enabled) { Text(label) }
    }
}

@Composable
private fun DataSection() {
    val context = LocalContext.current.applicationContext
    var texts by remember { mutableStateOf<DataTexts?>(null) }
    LaunchedEffect(Unit) {
        // Off the main thread, and all on one thread: the engine is opened, read and closed
        // here without a suspension in between. It learns nothing, so it writes no memory.
        texts = withContext(Dispatchers.IO) {
            val lexicon = try {
                Lexicon.install(context)
            } catch (e: IOException) {
                android.util.Log.w("kunchai", "lexicon copy failed", e)
                Lexicon.file(context)
            }
            val report = KunchaiEngine.open(lexicon, context.filesDir).use { it.lexiconError.ifEmpty { it.lexiconInfo } }
            DataTexts(
                lexicon = report,
                attribution = Lexicon.attribution(context),
                dataLicence = Lexicon.licence(context),
                codeLicence = context.assets.open("code/LICENSE").use { String(it.readBytes(), Charsets.UTF_8) },
            )
        }
    }
    Text(stringResource(R.string.data_title), style = MaterialTheme.typography.titleLarge)
    Text(stringResource(R.string.data_text), style = MaterialTheme.typography.bodyMedium)
    val t = texts
    if (t == null) {
        Text(stringResource(R.string.loading), style = MaterialTheme.typography.bodySmall)
        return
    }
    Text(t.lexicon, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    MarkdownText(t.attribution)
    Licence(stringResource(R.string.show_data_licence), t.dataLicence)
    Licence(stringResource(R.string.show_code_licence), t.codeLicence)
}

@Composable
private fun Licence(label: String, body: String) {
    var open by rememberSaveable(label) { mutableStateOf(false) }
    TextButton(onClick = { open = !open }) { Text(if (open) stringResource(R.string.hide_licence) else label) }
    if (open) {
        Text(body, style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace))
    }
}
