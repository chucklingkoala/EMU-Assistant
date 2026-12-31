package com.chucklingkoala.emuassistant

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.*

@Composable
internal fun EmulatorScreen(model: ProbeModel, keys: Keys, st: ListState) {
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
        when {
            choice != null -> choice = null
            !enabled -> worker?.cancel()
            else -> model.flow.back()
        }
    }
    choice?.let { item ->
        val cached = context.cachedApk(item).isFile
        ButtonPage(keys) {
            Say("Install ${item.name} ${item.version}?", Color.White, 22)
            Say("${if (cached) "Already downloaded" else "From ${item.source}"}, ${formatBytes(item.bytes)}. ${item.label}.")
            Say("${item.id}. EMU Assistant checks the file and its signature before Android asks you to confirm.", Look.GRAY, 13)
            Big(if (cached) "Install" else "Download and install", "Android may ask you to allow installs from EMU Assistant") {
                choice = null
                pendingId = item.id
                if (context.packageManager.canRequestPackageInstalls()) prepare(item)
                else runCatching {
                    permission.launch(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${context.packageName}")))
                }.onFailure { finish("Install settings unavailable on this device.") }
            }
            if (!cached) Big("Only download", "To install it later without a connection") {
                choice = null
                pendingId = item.id
                prepare(item, cacheOnly = true)
            }
            Side { Small("Back") { choice = null } }
        }
        return
    }
    val items = catalog.sortedByDescending { it in model.needed }
    ListPage(model, "Emulators", progress?.let { "${(it * 100).toInt()}%" }.orEmpty(), message.ifEmpty {
        if (model.needed.isEmpty()) pspSteps(model.psp != null, model.pspCount ?: 0) ?: "Choose one to install or open it."
        else "Needed for the games you copied: " + model.needed.joinToString { it.name }
    }, Look.ACCENT, back = { if (enabled) model.flow.back() else worker?.cancel() }) {
        progress?.let { LinearProgressIndicator({ it }, Modifier.fillMaxWidth().padding(bottom = 6.dp), color = Look.PURPLE, trackColor = Look.DEEP) }
        PadList(keys, st, emptyList(), items.size, { i ->
            val item = items[i]
            val installed = model.installedApps[item.id]
            val name = if (installed?.id == GOLD) "PPSSPP Gold" else item.name
            if (installed != null) Line(name, "${installed.version}, installed", noteColor = Look.GOOD)
            else Line(name, "${item.version}, ${formatBytes(item.bytes)}, " + if (context.cachedApk(item).isFile) "downloaded" else "from ${item.source}",
                noteColor = if (item in model.needed) Look.WARN else Look.GRAY)
        }) { hit ->
            if (hit is Hit.Row && enabled) {
                val item = items[hit.at]
                val installed = model.installedApps[item.id]
                if (installed == null) choice = item
                else runCatching {
                    context.startActivity(checkNotNull(context.packageManager.getLaunchIntentForPackage(installed.id)))
                }.onFailure { finish("Unable to open ${item.name}.") }
            }
        }
    }
}
