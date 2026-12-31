package com.chucklingkoala.emuassistant

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import com.chucklingkoala.emuassistant.usb.label
import com.chucklingkoala.emuassistant.usb.transport

class MainActivity : ComponentActivity() {
    private val model by viewModels<ProbeModel>()

    override fun onResume() {
        super.onResume()
        model.refresh()
        if (!model.busy) model.checkSetup()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme(
                primary = Color(0xFF73E2C1), surface = Color(0xFF10161F),
                surfaceVariant = Color(0xFF202C39), onPrimary = Color(0xFF00382E)
            )) {
                Surface(Modifier.fillMaxSize()) {
                    ProbeScreen(model) {
                        getSystemService(ClipboardManager::class.java)
                            ?.setPrimaryClip(ClipData.newPlainText("USB report", model.report))
                    }
                }
            }
        }
    }
}

@Composable
private fun ProbeScreen(model: ProbeModel, copy: () -> Unit) {
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) model.chooseDestination(it)
    }
    val media = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) model.chooseDestination(it, media = true)
    }
    var setup by remember { mutableStateOf(false) }
    if (model.showEmulators && !model.busy) {
        EmulatorScreen(model)
        return
    }
    if (setup && !model.busy) {
        SetupScreen(model, { pick.launch(model.initialFolder(false)) },
            { media.launch(model.initialFolder(true)) }, { setup = false })
        return
    }
    val entries = model.entries
    if (entries != null) {
        DriveBrowser(model, entries)
        return
    }
    val blocked = model.blocked
    var confirm by remember(blocked) { mutableStateOf(false) }
    if (confirm && blocked != null) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("Try exclusive USB access?") },
            text = {
                Text("Android may disconnect its storage driver for ${blocked.label()}. " +
                    "Interrupting a mounted drive can corrupt files. Continue only if the drive is " +
                    "unmounted and no other app is using it. The probe only reads disk data.")
            },
            confirmButton = {
                TextButton(onClick = { confirm = false; model.retryExclusive(blocked) }) {
                    Text("Drive is unmounted · retry")
                }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text("Cancel") } }
        )
    }
    val gap = Arrangement.spacedBy(12.dp)
    val accent = MaterialTheme.colorScheme.primary
    Column(Modifier.safeDrawingPadding().padding(20.dp), verticalArrangement = gap) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("EMU Assistant", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            TextButton(onClick = { model.showEmulators = true }, enabled = !model.busy) {
                Text(if (model.needed.isEmpty()) "Emulators" else "Emulators (${model.needed.size})")
            }
            TextButton(onClick = { setup = true }, enabled = !model.busy) { Text("ES-DE setup") }
            Text("USB  /  READ ONLY", color = accent, style = MaterialTheme.typography.labelLarge)
        }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val drives = @Composable {
                Column(verticalArrangement = gap) {
                    Text(model.hint)
                    Text("Save to · ${model.destinationLabel}", color = accent)
                    if (model.folderError.isNotEmpty()) {
                        Text(model.folderError, color = MaterialTheme.colorScheme.error)
                    }
                    if (model.devices.isEmpty() && model.storageHint.isNotEmpty()) {
                        Text(model.storageHint, style = MaterialTheme.typography.bodySmall)
                    }
                    Row(horizontalArrangement = gap) {
                        OutlinedButton(onClick = { pick.launch(model.initialFolder(false)) }, enabled = !model.busy) { Text("Choose folder") }
                        if (model.destination != null) TextButton(onClick = { model.chooseDestination(null) },
                            enabled = !model.busy) { Text("Reset") }
                    }
                    model.devices.forEach { drive ->
                        Card {
                            Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = gap) {
                                Text(drive.label(), style = MaterialTheme.typography.titleMedium)
                                Text(drive.transport())
                                Button(onClick = { model.start(drive) }, enabled = !model.busy) {
                                    Text("Open drive")
                                }
                            }
                        }
                    }
                    OutlinedButton(onClick = model::scan, enabled = !model.busy) { Text("Refresh devices") }
                }
            }
            val results = @Composable {
                Column(verticalArrangement = gap) {
                    if (!model.busy && model.blocked == null && model.report.isEmpty()) {
                        Text("PlayStation Portable", style = MaterialTheme.typography.titleLarge)
                        Text("ES-DE ${model.esDe?.version ?: "missing"}   ·   PPSSPP ${model.psp?.version ?: "missing"}")
                        Text(model.setupMessage())
                        Button(onClick = { setup = true }) { Text("Set up library") }
                        HorizontalDivider()
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Probe report", Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                        TextButton(onClick = copy, enabled = model.report.isNotEmpty() && !model.busy) {
                            Text("Copy report")
                        }
                    }
                    Text(model.saveStatus, style = MaterialTheme.typography.labelMedium, color = accent)
                    if (model.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                    if (blocked != null && !model.busy) {
                        Button(onClick = { confirm = true }) { Text("Try exclusive access") }
                    }
                    Text(model.report.ifEmpty { "Capacity, sector size and filesystem signatures will appear here." },
                        fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodyMedium)
                }
            }
            if (maxWidth >= 640.dp) {
                Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                    Box(Modifier.weight(0.42f).verticalScroll(rememberScrollState())) { drives() }
                    Box(Modifier.weight(0.58f).verticalScroll(rememberScrollState())) { results() }
                }
            } else {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = gap) {
                    drives()
                    results()
                }
            }
        }
    }
}
