package com.chucklingkoala.emuassistant

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.chucklingkoala.emuassistant.usb.Entry

@Composable
fun DriveBrowser(model: ProbeModel, entries: List<Entry>) {
    val folder = model.folder
    val up = { model.select(folder.substringBeforeLast('/', "")) }
    var systems by remember { mutableStateOf(false) }
    val selected = model.selected
    // A screen timeout can interrupt a long transfer. Release the screen as soon as copying ends.
    val view = LocalView.current
    DisposableEffect(view, model.copying) {
        view.keepScreenOn = model.copying
        onDispose { view.keepScreenOn = false }
    }
    BackHandler {
        if (!model.working) {
            if (folder.isEmpty()) model.closeDrive() else up()
        }
    }
    if (systems) {
        AlertDialog(
            onDismissRequest = { systems = false },
            title = { Text("Consoles · ${model.consoles.size}") },
            text = {
                LazyColumn(Modifier.heightIn(max = 280.dp)) {
                    items(model.consoles) { console ->
                        Text(console.title, Modifier.fillMaxWidth().clickable {
                            systems = false
                            model.select(console.path)
                        }.padding(vertical = 14.dp))
                    }
                }
            },
            confirmButton = { TextButton(onClick = { systems = false }) { Text("Back") } }
        )
    }
    model.preview?.let { batch ->
        val free = model.previewSpace
        val short = spaceShortage(batch.bytes, free)
        AlertDialog(
            onDismissRequest = model::dismissPreview,
            title = { Text("${batch.items.size} files · ${formatBytes(batch.bytes)}") },
            text = {
                LazyColumn(Modifier.heightIn(max = 260.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    item {
                        Text("Save to ${model.destinationLabel}", color = MaterialTheme.colorScheme.primary)
                        if (short > 0) {
                            Text("Not enough space · ${formatBytes(free ?: 0)} free. Free up ${formatBytes(short)} more.",
                                color = MaterialTheme.colorScheme.error)
                        } else Text(if (free == null) "Free space unknown · check the destination before copying."
                            else "${formatBytes(free)} free")
                        if (batch.items.any { it.relative.startsWith("psp/") }) {
                            if (model.destination == null) Text("Downloads is selected. For ES-DE, choose its ROM root before importing.")
                        }
                        val missing = model.missing(batch.items)
                        if (missing.isNotEmpty()) {
                            Text("Suggested after import · " + missing.joinToString { it.name })
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Checkbox(model.useOfflineApks, { model.useOfflineApks = it })
                                Text("Check EMUAssistant/apks on USB for offline installers")
                            }
                        }
                        Text("Only selected files will be copied. Include all tracks for multi-file games.")
                        if (batch.items.any { it.bytes >= GIB4 }) Text("4 GiB or larger · check that your destination supports large files.")
                    }
                    items(batch.items) { item ->
                        Text("${item.relative} · ${formatBytes(item.bytes)}", style = MaterialTheme.typography.bodySmall)
                    }
                }
            },
            confirmButton = {
                Button(onClick = model::confirmCopy, enabled = !model.working && short == 0L) { Text("Copy and verify") }
            },
            dismissButton = { TextButton(onClick = model::dismissPreview) { Text("Back") } }
        )
    }
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 16.dp, vertical = 6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (folder.isNotEmpty()) {
                OutlinedButton(onClick = up, enabled = !model.working) { Text("Up") }
            }
            Text("/$folder", Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.titleMedium)
            if (model.copying) {
                Button(onClick = model::cancelCopy) { Text("Cancel copy") }
            } else {
                model.pspSource?.let { source ->
                    if (folder != source) TextButton(onClick = { model.select(source) }, enabled = !model.working) {
                        Text("PSP")
                    }
                }
                if (model.consoles.isNotEmpty()) {
                    TextButton(onClick = { systems = true }, enabled = !model.working) { Text("Consoles") }
                } else model.romFolder?.let { roms ->
                    TextButton(onClick = { model.select(roms) }, enabled = !model.working) { Text("ROMs") }
                }
                OutlinedButton(onClick = model::closeDrive, enabled = !model.working) { Text("Close drive") }
            }
        }
        Text(model.status, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
        if (model.copying) LinearProgressIndicator(progress = { model.progress }, modifier = Modifier.fillMaxWidth())
        else if (model.working) LinearProgressIndicator(Modifier.fillMaxWidth())
        key(folder) {
            LazyColumn(Modifier.fillMaxWidth().weight(1f)) {
                items(entries) { item ->
                    val path = if (folder.isEmpty()) item.name else "$folder/${item.name}"
                    val checked = path in selected
                    ListItem(
                        headlineContent = { Text(item.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                        trailingContent = {
                            if (item.directory) Text("Open  ›", color = MaterialTheme.colorScheme.primary)
                            else Checkbox(checked, onCheckedChange = null)
                        },
                        modifier = Modifier.clickable(enabled = !model.working) {
                            if (item.directory) model.select(path)
                            else if (checked) selected.remove(path) else selected.add(path)
                        }
                    )
                    HorizontalDivider()
                }
            }
        }
        if (selected.isNotEmpty() && !model.copying) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(model.destinationLabel, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                TextButton(onClick = { selected.clear() }, enabled = !model.working) { Text("Clear") }
                Button(onClick = model::review, enabled = !model.working) { Text("Review (${selected.size})") }
            }
        }
    }
}
