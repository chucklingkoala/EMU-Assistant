package com.chucklingkoala.emuassistant

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*

@Composable
internal fun EmulatorScreen(model: ProbeModel) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var choice by remember { mutableStateOf<Emulator?>(null) }
    var pendingId by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf("") }
    var progress by remember { mutableStateOf<Float?>(null) }
    var worker by remember { mutableStateOf<Job?>(null) }
    val enabled = pendingId == null
    fun finish(text: String) {
        message = text
        pendingId = null
        progress = null
        model.installerEvent(text)
    }
    val install = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        val item = catalog.find { it.id == pendingId }
        model.checkSetup()
        val installed = item?.let { model.installedApps[it.id] }
        if (item != null && installed != null) {
            context.cachedApk(item).delete()
            finish("${item.name} ${installed.version} installed")
        } else finish("Installation cancelled or unsuccessful.")
    }
    fun prepare(item: Emulator, cacheOnly: Boolean = false) {
        worker = scope.launch {
            try {
                val current = currentCoroutineContext().job
                progress = 0f
                message = "Preparing ${item.name} · checking APK and signature"
                withContext(Dispatchers.IO) {
                    prepareApk(context, item) { bytes ->
                        current.ensureActive()
                        scope.launch { if (pendingId == item.id) progress = bytes.toFloat() / item.bytes }
                    }
                }
                current.ensureActive()
                progress = null
                if (cacheOnly) {
                    finish("${item.name} ${item.version} verified · ready to install offline")
                    return@launch
                }
                message = "Confirm ${item.name} in the Android installer."
                model.installerEvent("APK verified · ${item.name} ${item.version}")
                install.launch(installIntent(context, item))
            } catch (e: CancellationException) {
                finish("Download cancelled.")
                throw e
            } catch (e: Exception) {
                finish("Unable to install ${item.name} · ${e.message ?: e.javaClass.simpleName}")
            }
        }
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        val item = catalog.find { it.id == pendingId }
        if (item != null && context.packageManager.canRequestPackageInstalls()) prepare(item)
        else finish("Install permission declined. You can retry later.")
    }
    BackHandler {
        if (enabled) model.showEmulators = false else worker?.cancel()
    }
    choice?.let { item ->
        val cached = context.cachedApk(item).isFile
        AlertDialog(
            onDismissRequest = { choice = null },
            title = { Text("Install ${item.name} ${item.version}?") },
            text = {
                Text("${item.source} · ${formatBytes(item.bytes)}\n${item.id}\n\n" +
                    (if (cached) "Verify the cached APK." else "Download and verify the publisher’s APK.") +
                    " Android may ask you to allow installs from EMU Assistant. Review the system prompt to complete installation.")
            },
            confirmButton = {
                Button(onClick = {
                    choice = null
                    pendingId = item.id
                    if (context.packageManager.canRequestPackageInstalls()) prepare(item)
                    else runCatching {
                        permission.launch(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:${context.packageName}")))
                    }.onFailure { finish("Install settings unavailable on this device.") }
                }) { Text(if (cached) "Verify and install" else "Download and install") }
            },
            dismissButton = {
                Row {
                    if (!cached) TextButton(onClick = {
                        choice = null
                        pendingId = item.id
                        prepare(item, cacheOnly = true)
                    }) { Text("Download only") }
                    TextButton(onClick = { choice = null }) { Text("Cancel") }
                }
            }
        )
    }
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Emulators", Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall)
            if (progress != null) TextButton(onClick = { worker?.cancel() }) { Text("Cancel") }
            Button(enabled = enabled, onClick = { model.showEmulators = false }) { Text("Back") }
        }
        Text(message.ifEmpty {
            if (model.needed.isEmpty()) "Choose an emulator to install or open."
            else "Suggested for imported games · " + model.needed.joinToString { it.name }
        }, color = MaterialTheme.colorScheme.primary)
        progress?.let { LinearProgressIndicator(progress = { it }, modifier = Modifier.fillMaxWidth()) }
        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(catalog.sortedByDescending { it in model.needed }, key = { it.id }) { item ->
                val installed = model.installedApps[item.id]
                Card(Modifier.fillMaxWidth()) {
                    Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Column(Modifier.weight(1f)) {
                            val title = if (installed?.id == GOLD) "PPSSPP Gold" else item.name
                            Text("$title · ${installed?.version ?: item.version}", style = MaterialTheme.typography.titleMedium)
                            Text(item.label, style = MaterialTheme.typography.bodyMedium)
                            if (installed == null) {
                                val source = if (context.cachedApk(item).isFile) "Offline APK" else item.source
                                Text("$source · ${formatBytes(item.bytes)}", style = MaterialTheme.typography.labelMedium)
                            }
                        }
                        if (installed != null) {
                            OutlinedButton(enabled = enabled, onClick = {
                                runCatching {
                                    context.startActivity(checkNotNull(context.packageManager.getLaunchIntentForPackage(installed.id)))
                                }.onFailure { finish("Unable to open ${item.name}.") }
                            }) { Text("Open") }
                        } else {
                            Button(enabled = enabled, onClick = { choice = item }) { Text("Install") }
                        }
                    }
                }
            }
        }
    }
}
