package com.chucklingkoala.emuassistant

import android.app.Application
import android.app.PendingIntent
import android.content.*
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.Build
import android.net.Uri
import android.os.SystemClock
import android.provider.DocumentsContract
import android.os.storage.StorageManager
import androidx.compose.runtime.*
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.chucklingkoala.emuassistant.usb.*
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import java.util.concurrent.Executors

class ProbeModel(private val app: Application) : AndroidViewModel(app) {
    private companion object {
        val writer = Executors.newSingleThreadExecutor()
    }
    private val journal = ProbeLog(app.noBackupFilesDir)
    var saveStatus by mutableStateOf("")
        private set
    private var revision = 0
    private var writeFailed = false

    private fun record(line: String, newSession: Boolean = false) {
        val id = ++revision
        saveStatus = "Saving log…"
        writer.execute {
            val ok = runCatching { journal.append(line, newSession) }.isSuccess
            viewModelScope.launch {
                if (!ok) writeFailed = true
                if (id == revision) {
                    saveStatus = if (writeFailed) "Log incomplete · use Copy report" else "Log saved on device"
                }
            }
        }
    }

    private fun addLine(line: String) {
        report += "\n$line"
        record(line)
    }

    private val usb = app.getSystemService(UsbManager::class.java)
    private val permission = app.packageName + ".USB_PERMISSION"
    private var pending: UsbDevice? = null
    private data class Request(val path: String = "", val paths: List<String> = emptyList(), val plan: Batch? = null)
    val selected = mutableStateListOf<String>()
    var consoles by mutableStateOf(emptyList<Console>())
        private set
    internal var preview by mutableStateOf<Batch?>(null)
        private set
    var previewSpace by mutableStateOf<Long?>(null)
        private set
    var progress by mutableStateOf(0f)
        private set
    var destination by mutableStateOf<Uri?>(null)
        private set
    var destinationLabel by mutableStateOf("Downloads/EMU Assistant")
        private set
    var storageHint by mutableStateOf("")
        private set
    var folderError by mutableStateOf("")
        private set
    private var selectedCard: String? = null
    private var beforeUsb = emptySet<String>()
    private val folders = FolderStore(app)
    private val interests = app.getSharedPreferences("emulators", Context.MODE_PRIVATE)
    private var imported = interests.getStringSet("imported", emptySet()).orEmpty().toSet()
    internal var installedApps by mutableStateOf<Map<String, InstalledApp>>(emptyMap())
        private set
    internal var needed by mutableStateOf(emptyList<Emulator>())
        private set
    var showEmulators by mutableStateOf(false)
    var useOfflineApks by mutableStateOf(false)
    private var offerAfterClose = false

    internal fun missing(items: List<Pick>) = recommended(items, installedApps.keys)
    internal fun refreshEmulators() {
        installedApps = catalog.mapNotNull { item ->
            app.installed(*item.packages)?.let { item.id to it }
        }.toMap()
        needed = catalog.filter { it.id in imported && it.id !in installedApps }
    }

    internal fun installerEvent(line: String) = record(line)
    internal var esDe by mutableStateOf<InstalledApp?>(null)
        private set
    internal var psp by mutableStateOf<InstalledApp?>(null)
        private set
    var mediaLabel by mutableStateOf("")
        private set
    var pspCount by mutableStateOf<Int?>(null)
        private set
    var libraryError by mutableStateOf("")
        private set
    private var scanJob: Job? = null
    val pspSource get() = consoles.firstOrNull { it.name.equals("psp", true) }?.path
    fun initialFolder(media: Boolean) = folders.initial(media, beforeUsb)

    fun checkSetup() {
        refreshEmulators()
        esDe = app.installed(ES_DE)
        psp = app.installed(PPSSPP, GOLD)
        val tree = destination
        scanJob?.cancel()
        pspCount = null
        libraryError = ""
        record("Setup · ES-DE ${esDe?.version ?: "missing"} · PPSSPP ${psp?.version ?: "missing"}")
        if (tree == null) return
        scanJob = viewModelScope.launch {
            try {
                val count = withContext(Dispatchers.IO) { folders.countImages(tree) }
                pspCount = count
                record("ROM folder accessible · $count PSP images")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                libraryError = "ROM folder unavailable. Check the card or choose the folder again."
                record("ROM folder check failed · ${e.javaClass.simpleName}")
            }
        }
    }

    fun chooseDestination(uri: Uri?, media: Boolean = false, restoring: Boolean = false) {
        if (busy) return
        folderError = ""
        if (uri == null) {
            folders.save(media, null)
            if (media) {
                mediaLabel = ""
                return
            }
            destination = null
            destinationLabel = "Downloads/EMU Assistant"
            selectedCard = null
            checkSetup()
            return
        }
        runCatching {
            val id = DocumentsContract.getTreeDocumentId(uri)
            // A saved URI is not proof that the card predated the USB attachment.
            // Only the live beforeUsb set is passed to the exclusive-access guard.
            val known = if (restoring) setOf(id.substringBefore(':')) else beforeUsb
            val choice = classifyFolder(uri.authority, id, known)
            if (!media) require(!id.substringAfter(':').trimEnd('/').substringAfterLast('/').equals("psp", true)) {
                "Choose the ROM root above psp to avoid creating psp/psp."
            }
            val label = when (choice) {
                FolderChoice.PRIMARY -> "Internal storage/" + id.substringAfter(':')
                FolderChoice.CARD -> "SD card/" + id.substringAfter(':')
                FolderChoice.DOWNLOADS -> {
                    val doc = DocumentsContract.buildDocumentUriUsingTree(uri, id)
                    val columns = arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                    val folder = app.contentResolver.query(doc, columns, null, null, null)?.use {
                        if (it.moveToFirst()) it.getString(0) else null
                    }
                    if (folder == null || id == "downloads") "Downloads" else "Downloads/$folder"
                }
            }
            if (!restoring) folders.save(media, uri)
            if (media) {
                mediaLabel = label
                if (!folders.hasGrant(uri)) folderError = "Choose your media folder again to restore access."
                record("Media folder · $choice")
                return
            }
            selectedCard = if (choice == FolderChoice.CARD) id.substringBefore(':') else null
            destination = uri
            destinationLabel = label
            record("Destination selected · $choice")
            if (!restoring) checkSetup()
        }.onFailure {
            folderError = it.message ?: "Folder unavailable"
            addLine(folderError)
        }
    }
    private var requests: Channel<Request>? = null
    private var activeId: Int? = null
    @Volatile private var stopCopy = false
    var entries by mutableStateOf<List<Entry>?>(null)
        private set
    var folder by mutableStateOf("")
        private set
    var romFolder by mutableStateOf<String?>(null)
        private set
    var working by mutableStateOf(false)
        private set
    var copying by mutableStateOf(false)
        private set
    var status by mutableStateOf("")
        private set
    var devices by mutableStateOf(emptyList<UsbDevice>())
        private set
    var busy by mutableStateOf(false)
        private set
    var blocked by mutableStateOf<UsbDevice?>(null)
        private set
    var report by mutableStateOf("")
        private set
    var hint by mutableStateOf("")
        private set

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            refresh()
            val device = pending ?: return
            if (devices.none { it.deviceId == device.deviceId }) {
                fail("Drive disconnected while waiting for permission.")
            } else if (intent.action == permission) {
                pending = null
                // Immutable PendingIntent. Check the actual grant instead of trusting intent extras.
                if (usb?.hasPermission(device) == true) read(device)
                else fail("USB permission denied. Select the drive to try again.")
            }
        }
    }

    init {
        ContextCompat.registerReceiver(app, receiver, IntentFilter().apply {
            addAction(permission)
            addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED)
            addAction(UsbManager.ACTION_USB_DEVICE_DETACHED)
        }, ContextCompat.RECEIVER_NOT_EXPORTED)
        refresh()
        record("App opened · ${BuildConfig.VERSION_NAME} · ${Build.MODEL} · Android ${Build.VERSION.RELEASE}", true)
        record(hint)
        folders.get(false)?.let { chooseDestination(it, restoring = true) }
        folders.get(true)?.let { chooseDestination(it, media = true, restoring = true) }
        runCatching { NtfsVolume.loadReader() }
            .onSuccess { record("NTFS reader loaded") }
            .onFailure { record("NTFS reader unavailable: ${it.message}") }
        if (BuildConfig.DEBUG) checkTestImage()
    }

    // Optional debug-only fixture: ntfs 0.4.0 testdata/testfs1, staged via run-as.
    private fun checkTestImage() = viewModelScope.launch {
        val file = app.noBackupFilesDir.resolve("testfs1")
        if (!file.exists()) return@launch
        val result = runCatching {
            withContext(Dispatchers.IO) {
                require(file.length() == 2097152L)
                val volume = NtfsVolume.openTestImage(file.readBytes())
                check(volume.list("").any { it.name == "many_subdirs" && it.directory })
                check(volume.list("MANY_subdirs").size == 512)
                val buffer = java.io.ByteArrayOutputStream()
                check(volume.copy("1000-bytes-file", buffer, 1000L) == 1000L)
                check(buffer.toString("UTF-8") == "12345".repeat(200))
                val sample = """{"format":1,"complete":true,"catalog":{"roots":{"rom_dir":"D:/ROMs"},
                    "systems":[{"name":"psx","fullname":"PlayStation","rom_dir":"D:/ROMs/psx"},
                    {"name":"snes","fullname":"SNES","rom_dir":"D:/ROMs/snes"}]}}"""
                val catalog = volume.parseManifest(sample)
                check(catalog.consoles.map { it.path } == listOf("ROMs/psx", "ROMs/snes"))
                check(volume.parseManifest(sample.replace("true", "false")).consoles.isEmpty())
                val plan = planBatch(listOf("file-with-12345", "1000-bytes-file"), null, size = volume::size)
                check(plan.bytes == 1005L)
                for (pick in plan.items) {
                    importFile(app, volume, pick.source, testOnly = true, planned = pick.bytes) { _, _ -> }
                }
                check(file.delete()) { "Could not remove temporary test disk" }
                "passed · 512 directories · 2 consoles · 2 verified temporary downloads · 1005 bytes"
            }
        }
        record("NTFS fixture · " + result.getOrElse { "failed · $it" })
    }

    override fun onCleared() {
        closeDrive()
        app.unregisterReceiver(receiver)
    }

    fun refresh() {
        val all = usb?.deviceList?.values.orEmpty()
        devices = all.filter { it.isStorage() }.sortedBy { it.deviceId }
        if (devices.isEmpty() && usb != null) {
            beforeUsb = app.getSystemService(StorageManager::class.java)?.storageVolumes.orEmpty()
                .filter { it.isRemovable && it.state == "mounted" }.mapNotNull { it.uuid }.toSet()
            storageHint = if (beforeUsb.isEmpty()) {
                "No portable SD card visible. Cards set up as internal storage have no separate folder here."
            } else "Portable storage detected. Choose its folder before connecting USB."
        }
        if (activeId != null && devices.none { it.deviceId == activeId }) closeDrive()
        if (devices.none { it.deviceId == blocked?.deviceId }) blocked = null
        hint = when {
            usb == null -> "USB Host is unavailable on this device."
            all.isEmpty() -> "Connect a USB drive with a data cable, then refresh."
            devices.isEmpty() -> "Android sees ${all.size} USB device(s), but no mass storage interface."
            else -> "Choose a drive to check its partition table."
        }
    }

    fun scan() {
        refresh()
        record("Refresh · ${devices.size} storage device(s) · $hint", true)
    }

    private fun fail(reason: String) {
        addLine("Stopped · $reason")
        pending = null
        busy = false
    }

    fun start(device: UsbDevice) {
        if (busy || usb == null) return
        blocked = null
        busy = true
        report = "${Build.MODEL} · Android ${Build.VERSION.RELEASE} · ${BuildConfig.VERSION_NAME}"
        record("Probe started · $report", true)
        addLine(device.label())
        addLine(device.transport())
        try {
            if (usb.hasPermission(device)) return read(device)
            pending = device
            addLine("Requesting USB permission…")
            val result = PendingIntent.getBroadcast(app, device.deviceId,
                Intent(permission).setPackage(app.packageName), PendingIntent.FLAG_IMMUTABLE)
            usb.requestPermission(device, result)
        } catch (e: Exception) {
            fail(e.message ?: "Unable to request USB access.")
        }
    }

    fun retryExclusive(device: UsbDevice) {
        if (busy || blocked !== device) return
        blocked = null
        busy = true
        addLine("Retrying with exclusive access")
        read(device, exclusive = true)
    }

    fun closeDrive() {
        stopCopy = true
        requests?.close()
    }

    fun cancelCopy() { stopCopy = true }

    fun select(path: String) = enqueue(Request(path))
    fun review() = enqueue(Request(paths = selected.toList()))
    fun dismissPreview() { preview = null }
    fun confirmCopy() {
        val batch = preview ?: return
        preview = null
        enqueue(Request(plan = batch))
    }

    private fun enqueue(request: Request) {
        if (working) return
        if (requests?.trySend(request)?.isSuccess == true) {
            stopCopy = false
            working = true
            copying = request.plan != null
            progress = 0f
            status = when {
                copying -> "Starting copy…"
                request.paths.isNotEmpty() -> "Checking file sizes…"
                else -> "Reading folder…"
            }
        }
    }

    private suspend fun browse(volume: NtfsVolume, queue: Channel<Request>) {
        val root = volume.list("")
        withContext(Dispatchers.Main) {
            addLine("NTFS root · ${root.size} entries")
        }
        val export = runCatching { volume.manifest(root) }
        withContext(Dispatchers.Main) {
            val info = export.getOrNull()
            consoles = info?.consoles.orEmpty()
            romFolder = info?.takeIf { it.complete }?.romFolder
            status = when {
                export.isFailure -> "Manifest unreadable · ${export.exceptionOrNull()?.message}"
                info == null -> "No manifest found · browse manually"
                !info.complete -> "Incomplete export · check files before copying"
                else -> "Manifest read · ${info.consoles.size} of ${info.systems} systems mapped"
            }
            addLine(status)
            folder = ""
            entries = root
        }
        for (request in queue) {
            try {
                if (request.plan != null) {
                    transfer(volume, request.plan)
                } else if (request.paths.isNotEmpty()) {
                    val batch = planBatch(request.paths, romFolder, pspSource, volume::size)
                    val free = freeSpace(app, selectedCard)
                    withContext(Dispatchers.Main) {
                        useOfflineApks = false
                        status = "${batch.items.size} selected · ${formatBytes(batch.bytes)}"
                        addLine("Selection · $status · files ≥4 GiB: ${batch.items.count { it.bytes >= GIB4 }}" +
                            " · free: ${free?.let(::formatBytes) ?: "unknown"}")
                        previewSpace = free
                        preview = batch
                    }
                } else {
                    val list = if (request.path.isEmpty()) root else volume.list(request.path)
                    withContext(Dispatchers.Main) {
                        folder = request.path
                        entries = list
                        status = "Folder read · ${list.size} entries"
                        addLine(status)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                withContext(Dispatchers.Main) {
                    status = "Operation stopped · ${e.message ?: e.javaClass.simpleName}"
                    addLine(status)
                }
            } finally {
                withContext(Dispatchers.Main) { working = false; copying = false }
            }
        }
    }

    private suspend fun transfer(volume: NtfsVolume, batch: Batch) {
        val job = currentCoroutineContext().job
        val started = SystemClock.elapsedRealtime()
        var completed = 0L
        var next = 0L
        val tree = destination
        val card = selectedCard
        val count = batch.items.size
        withContext(Dispatchers.Main) {
            addLine("Batch · $count files · ${batch.bytes} bytes · " + if (tree == null) "Downloads" else "chosen folder")
        }
        // Check the whole batch first so a full card stops it before anything is written.
        requireSpace(batch.bytes, freeSpace(app, card))
        batch.items.forEachIndexed { index, pick ->
            check(!stopCopy && job.isActive) { "Copy cancelled." }
            val result = importFile(app, volume, pick.source, tree = tree, card = card,
                relative = pick.relative, planned = pick.bytes) { bytes, verify ->
                check(!stopCopy && job.isActive) { "Copy cancelled." }
                val now = SystemClock.elapsedRealtime()
                if (now >= next || bytes == pick.bytes) {
                    next = now + 250
                    val stats = measure(batch.bytes, completed, pick.bytes, bytes, verify, now - started)
                    val phase = if (verify) "Verifying" else "Copying"
                    val rate = "%.1f MiB/s".format(stats.mibPerSecond)
                    val eta = stats.eta?.let { "${it / 60}m ${it % 60}s left" } ?: "Estimating…"
                    viewModelScope.launch {
                        progress = stats.fraction
                        status = "$phase ${index + 1}/$count · ${(progress * 100).toInt()}% · $rate · $eta"
                    }
                }
            }
            completed += pick.bytes
            withContext(Dispatchers.Main) {
                selected.remove(pick.source)
                val missingApps = missing(listOf(pick))
                if (missingApps.isNotEmpty()) {
                    imported = imported + missingApps.map { it.id }
                    interests.edit().putStringSet("imported", imported).apply()
                    offerAfterClose = true
                }
                addLine("File ${index + 1}/$count · $result")
            }
        }
        val pending = missing(batch.items)
        if (pending.isNotEmpty() && useOfflineApks) {
            for (emulator in pending) {
                if (stopCopy || !job.isActive) break
                withContext(Dispatchers.Main) { status = "Checking USB for ${emulator.name}…" }
                val message = try {
                    prepareApk(app, emulator, volume)
                    "${emulator.name} · verified APK available offline"
                } catch (e: Exception) {
                    "${emulator.name} · offline APK unavailable · ${e.message}"
                }
                withContext(Dispatchers.Main) { addLine(message) }
            }
        }
        withContext(Dispatchers.Main) {
            status = "Verified $count files · ${formatBytes(completed)}"
            if (pending.isNotEmpty()) status += " · Close drive to install emulators"
            addLine("$status · ${SystemClock.elapsedRealtime() - started} ms")
        }
    }

    private fun read(device: UsbDevice, exclusive: Boolean = false) {
        viewModelScope.launch {
            val queue = Channel<Request>(1)
            requests = queue
            activeId = device.deviceId
            try {
                if (!exclusive) addLine("USB permission granted")
                withContext(Dispatchers.IO) {
                    val storage = if (exclusive) checkNotNull(app.getSystemService(StorageManager::class.java)) else null
                    probe(checkNotNull(usb), device, storage, selectedCard, beforeUsb, { browse(it, queue) }) { line ->
                        viewModelScope.launch { addLine(line) }
                    }
                }
                addLine("Read complete · connection closed")
            } catch (e: InterfaceBusy) {
                blocked = device
                addLine("Interface busy. Close other USB apps or try exclusive access.")
            } catch (e: LinkageError) {
                fail("NTFS library unavailable · ${e.message}")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                fail(e.message ?: e.javaClass.simpleName)
            } finally {
                queue.close()
                requests = null
                activeId = null
                entries = null
                selected.clear()
                preview = null
                consoles = emptyList()
                working = false
                copying = false
                busy = false
                refresh()
                checkSetup()
                if (offerAfterClose && needed.isNotEmpty()) showEmulators = true
                offerAfterClose = false
            }
        }
    }
}
