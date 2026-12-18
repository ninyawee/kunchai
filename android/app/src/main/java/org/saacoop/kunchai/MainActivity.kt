package org.saacoop.kunchai

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

/**
 * The launcher screen. For now it opens the engine once and shows what it loaded, so the
 * bridge can be seen working; it becomes the setup screen.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
                Scaffold { padding -> Status(Modifier.padding(padding)) }
            }
        }
    }
}

/** What opening the engine said. */
private data class EngineStatus(val lexicon: String, val memory: String, val attribution: String)

@Composable
private fun Status(modifier: Modifier) {
    val context = LocalContext.current.applicationContext
    var status by remember { mutableStateOf<EngineStatus?>(null) }
    LaunchedEffect(Unit) {
        // Off the main thread, and all on one thread: the engine is opened, read and closed
        // here without a suspension in between.
        status = withContext(Dispatchers.IO) {
            val lexicon = try {
                Lexicon.install(context)
            } catch (e: IOException) {
                android.util.Log.w("kunchai", "lexicon copy failed", e)
                Lexicon.file(context)
            }
            KunchaiEngine.open(lexicon, context.filesDir).use { engine ->
                EngineStatus(
                    lexicon = engine.lexiconError.ifEmpty { engine.lexiconInfo },
                    memory = engine.memoryError,
                    attribution = Lexicon.attribution(context),
                )
            }
        }
    }
    Column(
        modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineMedium)
        val s = status
        if (s == null) {
            Text(stringResource(R.string.loading))
        } else {
            Text(s.lexicon, style = MaterialTheme.typography.bodyMedium)
            if (s.memory.isNotEmpty()) Text(s.memory, style = MaterialTheme.typography.bodyMedium)
            Text(s.attribution, style = MaterialTheme.typography.bodySmall)
        }
    }
}
