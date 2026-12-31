package com.chucklingkoala.emuassistant

import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

internal fun ProbeModel.setupMessage() = when {
    libraryError.isNotEmpty() -> libraryError
    destination != null && pspCount == null -> "Checking the PSP folder…"
    else -> setupSteps(esDe != null, psp != null, destination != null, pspCount ?: 0)
}

@Composable
private fun AppAction(name: String, installed: InstalledApp?, url: String) {
    val context = LocalContext.current
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("$name · ${installed?.version ?: "not installed"}", Modifier.weight(1f))
        OutlinedButton(onClick = {
            val intent = installed?.let { context.packageManager.getLaunchIntentForPackage(it.id) }
                ?: Intent(Intent.ACTION_VIEW, Uri.parse(url))
            runCatching { context.startActivity(intent) }.onFailure {
                Toast.makeText(context, "Could not open $name", Toast.LENGTH_SHORT).show()
            }
        }) { Text(if (installed != null) "Open" else "Get app") }
    }
}

@Composable
internal fun SetupScreen(model: ProbeModel, roms: () -> Unit, media: () -> Unit, back: () -> Unit) {
    BackHandler(onBack = back)
    val gap = Arrangement.spacedBy(10.dp)
    val accent = MaterialTheme.colorScheme.primary
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp), verticalArrangement = gap) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("ES-DE setup", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            TextButton(onClick = model::checkSetup) { Text("Recheck") }
            Button(onClick = back) { Text("Back to drives") }
        }
        val library = @Composable {
            Column(verticalArrangement = gap) {
                Text("Library folders", style = MaterialTheme.typography.titleLarge)
                Text("Select the ROM root ES-DE uses, such as _EMU on the card. Android grants access to each app separately.")
                Text(model.destination?.let { model.destinationLabel } ?: "No ROM root selected",
                    color = accent)
                Row(horizontalArrangement = gap) {
                    Button(onClick = roms) { Text("Choose ROM root") }
                    if (model.destination != null) TextButton(onClick = { model.chooseDestination(null) }) { Text("Reset") }
                }
                if (model.folderError.isNotBlank()) Text(model.folderError, color = MaterialTheme.colorScheme.error)
                HorizontalDivider()
                Text("Media · " + model.mediaLabel.ifEmpty { "Optional" }, color = accent)
                Text("Remember ES-DE’s downloaded_media folder for future artwork imports. No media is copied in this build.")
                Row(horizontalArrangement = gap) {
                    OutlinedButton(onClick = media) { Text("Choose media") }
                    if (model.mediaLabel.isNotEmpty()) TextButton(onClick = { model.chooseDestination(null, true) }) { Text("Reset") }
                }
            }
        }
        val launch = @Composable {
            Column(verticalArrangement = gap) {
                Text("PSP setup", style = MaterialTheme.typography.titleLarge)
                AppAction("ES-DE", model.esDe, "https://es-de.org/")
                if (model.psp == null) {
                    Button(onClick = { model.showEmulators = true }) { Text("Install PPSSPP") }
                } else {
                    AppAction(if (model.psp?.id == GOLD) "PPSSPP Gold" else "PPSSPP",
                        model.psp, "https://www.ppsspp.org/download/")
                }
                model.pspCount?.let { Text("PSP files found · $it", color = accent) }
                Text(model.setupMessage())
                Text("After importing, close the drive. In PPSSPP, use Browse to select the psp folder. Then open ES-DE and set Other settings → Alternative emulators → PSP to PPSSPP (Standalone).",
                    style = MaterialTheme.typography.bodySmall)
            }
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            if (maxWidth >= 640.dp) {
                Row(horizontalArrangement = Arrangement.spacedBy(28.dp)) {
                    Box(Modifier.weight(1f).verticalScroll(rememberScrollState())) { library() }
                    Box(Modifier.weight(1f).verticalScroll(rememberScrollState())) { launch() }
                }
            } else {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = gap) {
                    library()
                    HorizontalDivider()
                    launch()
                }
            }
        }
    }
}
