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

    private sealed interface Request {
        class Browse(val path: String) : Request
        class Open(val console: Console) : Request
        /** [games]: the keys of the games to tick, or all of them. */
        class Choose(val consoles: List<Console>, val games: Set<String>? = null, val restoring: Boolean = false) : Request
        /** Finds what is on the device already for consoles that are not remembered yet. */
        data object Compare : Request
        class Review(val files: List<DriveFile>, val drop: Library) : Request
        class Copy(val batch: Batch, val info: InfoPlan?, val drop: Removal?) : Request
        /** Looks up the theme of the PC, or copies it. */
        class Theme(val copy: Boolean) : Request
        val copies get() = this is Copy || this is Theme && copy
    }

    internal val flow = Flow()
    /** The ticked games: files by game by console folder. Files picked while browsing are under "". */
    internal var picks by mutableStateOf<Library>(emptyMap())
        private set
    /** The games of the drive that are on the device, looked up when the drive is opened and after each copy. */
    internal var installed by mutableStateOf<Library>(emptyMap())
        private set
    /** [installed] was looked up. Until then the ticks don't say what is here. */
    var compared by mutableStateOf(false)
        private set
    /** How many games the consoles have, for those that were read. */
    internal var totals by mutableStateOf<Map<String, Int>>(emptyMap())
        private set
    internal val adding by derivedStateOf { without(picks, installed) }
    internal val dropping by derivedStateOf { without(installed, picks) }
    private fun sizeOf(games: Library) = games.values.sumOf { list -> list.values.sumOf { files -> files.sumOf { it.bytes } } }
    val addGames get() = adding.values.sumOf { it.size }
    val addBytes by derivedStateOf { sizeOf(adding) }
    val dropGames get() = dropping.values.sumOf { it.size }
    val dropBytes by derivedStateOf { sizeOf(dropping) }
    /** What was ticked in a console that is off now. */
    private val parked = mutableMapOf<String, Map<String, List<DriveFile>>>()
    internal class Chosen(val games: Int, val bytes: Long)
    internal val chosen by derivedStateOf {
        picks.mapValues { (_, games) -> Chosen(games.size, games.values.sumOf { files -> files.sumOf { it.bytes } }) }
    }
    val chosenBytes get() = chosen.values.sumOf { it.bytes }
    val chosenGames get() = chosen.values.sumOf { it.games }

    private val ticks = Ticks(app.noBackupFilesDir.resolve("ticked.tsv"))
    private var restoring = 0
    /** What is remembered about the consoles, by their lowercase folder on the device. */
    internal var tallies by mutableStateOf<Map<String, Tally>>(emptyMap())
        private set
    internal fun tallyOf(target: Console) = tallies[homeOf(target).lowercase()]
    /** The games of the open console that were copied before. */
    internal var before by mutableStateOf<Set<String>>(emptySet())
        private set
    private fun homeOf(target: Console) = placeOf("${target.path}/x", romFolder, pspSource).substringBeforeLast('/')

    /** The console whose games are listed, and those games once they are read. */
    var console by mutableStateOf<Console?>(null)
        private set
    internal var games by mutableStateOf<List<Game>?>(null)
        private set
    internal var view by mutableStateOf(GamesView())
    /** Why the last thing that was asked for did not work. */
    var problem by mutableStateOf("")
        private set
    /** The file that is copied now. */
    var current by mutableStateOf("")
        private set
    var consoles by mutableStateOf(emptyList<Console>())
        private set
    internal var preview by mutableStateOf<Batch?>(null)
        private set
    var previewSpace by mutableStateOf<Long?>(null)
        private set
    var progress by mutableStateOf(0f)
        private set
    /** What the drive knows about the reviewed games, when ES-DE's folder is chosen. */
    internal var previewInfo by mutableStateOf<InfoPlan?>(null)
        private set
    internal var previewDrop by mutableStateOf<Removal?>(null)
        private set
    /** Files are being removed now. */
    var removing by mutableStateOf(false)
        private set
    private var artSpace: Long? = null
    internal var space by mutableStateOf<Space?>(null)
        private set
    /** Lowercase names the destination already has of the open console. */
    var here by mutableStateOf<Set<String>>(emptySet())
        private set
    var esDeFolder by mutableStateOf<Uri?>(null)
        private set
    var esDeLabel by mutableStateOf("")
        private set
    private var esDeCard: String? = null
    private var mediaFolder by mutableStateOf<Uri?>(null)
    private var mediaCard: String? = null
    /** Where ES-DE keeps its artwork, when that is not in its own folder. */
    var movedMedia by mutableStateOf<String?>(null)
        private set
    val artReady get() = esDeFolder != null && (mediaFolder != null || movedMedia == null)
    var destination by mutableStateOf<Uri?>(null)
        private set
    var destinationLabel by mutableStateOf("Downloads/EMU Assistant")
        private set
    var storageHint by mutableStateOf("")
        private set
    var folderError by mutableStateOf("")
        private set
    private var selectedCard: String? = null
    val onCard get() = selectedCard != null
    /** Titles or artwork would be imported for the reviewed games. */
    val infoWork get() = previewInfo?.let { withInfo && it.described > 0 || withArt && it.artwork.isNotEmpty() } == true
    /** The theme ES-DE uses on the PC, when ES-DE's folder is chosen here and the drive names one. */
    internal var theme by mutableStateOf<ThemePlan?>(null)
        private set
    /** Bytes missing for the theme. */
    var themeShortage by mutableStateOf(0L)
        private set
    private var beforeUsb = emptySet<String>()
    private val folders = FolderStore(app)
    private val interests = app.getSharedPreferences("emulators", Context.MODE_PRIVATE)
    private var imported = interests.getStringSet("imported", emptySet()).orEmpty().toSet()
    internal var installedApps by mutableStateOf<Map<String, InstalledApp>>(emptyMap())
        private set
    internal var needed by mutableStateOf(emptyList<Emulator>())
        private set
    var useOfflineApks by mutableStateOf(false)
    private val options = app.getSharedPreferences("library", Context.MODE_PRIVATE)
    var withInfo by mutableStateOf(options.getBoolean("info", true))
        private set
    var withArt by mutableStateOf(options.getBoolean("art", true))
        private set
    private var offerAfterClose = false

    fun chooseInfo(on: Boolean) { withInfo = on; options.edit().putBoolean("info", on).apply() }
    fun chooseArt(on: Boolean) { withArt = on; options.edit().putBoolean("art", on).apply() }

    private val artCard get() = if (mediaFolder != null) mediaCard else esDeCard
    private val artBytes get() = if (withArt) previewInfo?.bytes ?: 0 else 0
    val previewBytes get() = (preview?.bytes ?: 0) + if (artCard == selectedCard) artBytes else 0

    /** Bytes missing for the reviewed games and their artwork. */
    fun shortage() = maxOf(spaceShortage(previewBytes, previewSpace?.plus(previewFreed)),
        if (artCard == selectedCard) 0 else spaceShortage(artBytes, artSpace?.plus(previewDrop?.artBytes ?: 0)))
    /** What removing makes free where the games are. */
    val previewFreed get() = freedBy(previewDrop)
    private fun freedBy(drop: Removal?) = drop?.let { it.bytes + if (artCard == selectedCard) it.artBytes else 0 } ?: 0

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
    internal fun initialFolder(slot: Slot) = folders.initial(slot, beforeUsb)

    fun checkSetup() {
        refreshEmulators()
        esDe = app.installed(ES_DE)
        psp = app.installed(PPSSPP, GOLD)
        val tree = destination
        val esTree = esDeFolder
        scanJob?.cancel()
        viewModelScope.launch {
            space = withContext(Dispatchers.IO) { runCatching { volumeSpace(app, selectedCard) }.getOrNull() }
            if (esTree != null) runCatching {
                withContext(Dispatchers.IO) { readText(app.contentResolver, esTree, "settings/es_settings.xml") }
            }.onSuccess { movedMedia = it?.let(::customMedia) }
                .onFailure { folderError = "ES-DE folder unavailable. Choose it again."; record("ES-DE folder check failed · ${it.javaClass.simpleName}") }
        }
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

    internal fun chooseDestination(uri: Uri?, slot: Slot = Slot.ROMS, restoring: Boolean = false) {
        if (copying) return
        folderError = ""
        preview = null
        if (uri == null) {
            folders.save(slot, null)
            if (slot == Slot.MEDIA) {
                mediaLabel = ""
                mediaFolder = null
                return
            }
            if (slot == Slot.ES_DE) {
                esDeLabel = ""
                esDeFolder = null
                movedMedia = null
                return
            }
            if (entries != null) adopt(emptyMap())
            destination = null
            destinationLabel = "Downloads/EMU Assistant"
            selectedCard = null
            checkSetup()
            if (entries != null) compare()
            return
        }
        runCatching {
            val id = DocumentsContract.getTreeDocumentId(uri)
            // A saved URI is not proof that the card predated the USB attachment.
            // Only the live beforeUsb set is passed to the exclusive-access guard.
            val known = if (restoring) setOf(id.substringBefore(':')) else beforeUsb
            val choice = classifyFolder(uri.authority, id, known)
            if (slot == Slot.ROMS) require(!id.substringAfter(':').trimEnd('/').substringAfterLast('/').equals("psp", true)) {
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
            val card = if (choice == FolderChoice.CARD) id.substringBefore(':') else null
            if (slot == Slot.ES_DE && !restoring) {
                val names = folderDocs(app.contentResolver, uri, "").orEmpty().map { it.name.lowercase() }
                require(names.any { it in setOf("gamelists", "settings", "downloaded_media") }) {
                    "That is not ES-DE's own folder. It is usually named ES-DE and holds gamelists and settings."
                }
            }
            if (!restoring) folders.save(slot, uri)
            if (slot != Slot.ROMS) {
                if (slot == Slot.MEDIA) {
                    mediaLabel = label
                    mediaFolder = uri
                    mediaCard = card
                } else {
                    esDeLabel = label
                    esDeFolder = uri
                    esDeCard = card
                }
                if (!folders.hasGrant(uri)) folderError = "Choose your ${if (slot == Slot.MEDIA) "media" else "ES-DE"} folder again to restore access."
                record("${slot.name} folder · $choice")
                if (!restoring) checkSetup()
                if (entries != null) compare()
                return
            }
            if (entries != null) adopt(emptyMap())
            here = emptySet()
            selectedCard = card
            destination = uri
            destinationLabel = label
            record("Destination selected · $choice")
            if (!restoring) checkSetup()
            if (entries != null) compare()
        }.onFailure {
            folderError = it.message ?: "Folder unavailable"
            addLine(folderError)
        }
    }
    private var requests: Channel<Request>? = null
    private var activeId: Int? = null
    @Volatile private var stopCopy = false
    @Volatile private var closing = false
    private var queued = 0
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
        Slot.entries.forEach { slot -> folders.get(slot)?.let { chooseDestination(it, slot, restoring = true) } }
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
            all.isEmpty() -> "Plug in the drive with your games."
            devices.isEmpty() -> "Android sees ${all.size} USB device(s), but no mass storage interface."
            else -> ""
        }
    }

    fun scan() {
        refresh()
        record("Refresh · ${devices.size} storage device(s) · $hint", true)
    }

    private fun fail(reason: String) {
        addLine("Stopped · $reason")
        problem = reason
        pending = null
        busy = false
    }

    fun start(device: UsbDevice) {
        if (busy || usb == null) return
        blocked = null
        problem = ""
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
        problem = ""
        busy = true
        flow.home()
        addLine("Retrying with exclusive access")
        read(device, exclusive = true)
    }

    fun closeDrive() {
        closing = true
        requests?.close()
    }

    /** Stops the copy, or whatever is being looked up. */
    fun stop() { stopCopy = true }

    fun browse(path: String) = enqueue(Request.Browse(path))

    internal fun openGames(target: Console) {
        console = target
        games = null
        here = emptySet()
        view = GamesView()
        flow.open(Screen.GAMES)
        enqueue(Request.Open(target))
    }

    /** Some of its games ticked become all, all become none, and none become what they were before. */
    internal fun toggle(target: Console) {
        val now = picks[target.path]
        val all = totals[target.path]
        when {
            now == null -> parked.remove(target.path)?.let { setPicks(target.path, it) } ?: enqueue(Request.Choose(listOf(target)))
            all != null && now.size >= all -> setPicks(target.path, null)
            else -> {
                parked[target.path] = now
                enqueue(Request.Choose(listOf(target)))
            }
        }
    }

    internal fun chooseConsoles(on: Boolean) {
        if (!on) {
            parked.clear()
            picks = emptyMap()
            preview = null
            saveTicks()
        } else enqueue(Request.Choose(consoles))
    }

    /** Ticks what is on the device and nothing else. */
    internal fun resetPicks() {
        parked.clear()
        picks = installed
        preview = null
        saveTicks()
    }

    /** Takes over what is on the device now. Ticks for games that are still to be copied stay. */
    private fun adopt(found: Library) {
        picks = ticksFor(picks, installed, found).filterValues { it.isNotEmpty() }
        installed = found
        parked.clear()
        preview = null
        saveTicks()
    }

    internal fun choose(target: Console, list: List<Game>, on: Boolean) {
        val now = picks[target.path].orEmpty()
        if (!on) return setPicks(target.path, now - list.map { it.key }.toSet())
        val back = installed[target.path].orEmpty().filterKeys { key -> list.any { it.key == key } }
        if (back.isNotEmpty()) setPicks(target.path, now + back)
        val new = list.filter { it.key !in now && it.key !in back }
        val (folders, files) = new.partition { it.bytes == null }
        if (files.isNotEmpty()) setPicks(target.path, now + back + files.associate { game ->
            game.key to game.entries.map { DriveFile("${target.path}/${it.name}", it.size) }
        })
        // what is in a folder has to be looked up on the drive
        if (folders.isNotEmpty()) enqueue(Request.Choose(listOf(target), folders.map { it.key }.toSet()))
    }

    internal fun toggleFile(path: String, bytes: Long) {
        val now = picks[""].orEmpty()
        setPicks("", if (path in now) now - path else now + (path to listOf(DriveFile(path, bytes))))
    }

    private fun setPicks(path: String, games: Map<String, List<DriveFile>>?) {
        picks = if (games.isNullOrEmpty()) picks - path else picks + (path to games)
        preview = null
        saveTicks()
    }

    private fun saveTicks() {
        // while the old ones are put back, only a part of them is known
        if (restoring > 0) return
        // what is here is found again by looking. A game that was to be removed stays unless that is asked again.
        val now = adding.filterKeys { it.isNotEmpty() }.mapValues { it.value.keys }
        writer.execute { runCatching { ticks.save(now) } }
    }

    /** Looks at what copying and removing would do. The Manage games screen asks for it whenever that is not known. */
    fun review() {
        if (preview == null && !working && chosenGames + dropGames > 0)
            enqueue(Request.Review(picks.values.flatMap { it.values }.flatten().distinctBy { it.path }.sortedBy { it.path }, dropping))
    }

    fun confirmCopy() {
        val batch = preview ?: return
        val info = previewInfo
        if (enqueue(Request.Copy(batch, info, previewDrop))) {
            preview = null
            flow.working()
        }
    }

    fun getTheme() {
        if (enqueue(Request.Theme(copy = true))) flow.working()
    }

    /** Looks at what this device has already. */
    private fun compare() {
        enqueue(Request.Theme(copy = false))
        if (enqueue(Request.Compare)) compared = false
    }

    private fun enqueue(request: Request): Boolean {
        val copy = request.copies
        if (copying || copy && working) return false
        if (requests?.trySend(request)?.isSuccess != true) return false
        if (queued++ == 0) stopCopy = false
        working = true
        copying = copy
        progress = 0f
        current = ""
        problem = ""
        status = when (request) {
            is Request.Copy -> "Getting ready…"
            is Request.Theme -> "Looking at the theme…"
            is Request.Review, Request.Compare -> "Looking at what is here already…"
            else -> "Listing the games on the drive…"
        }
        return true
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
                export.isFailure -> "The list of games on this drive can't be read: ${export.exceptionOrNull()?.message}"
                info == null -> "This drive has no games from EMU Assistant. You can still pick files by hand."
                !info.complete -> "The last copy to this drive was not finished. Copy to it again on the PC, or pick files by hand."
                else -> "${info.consoles.size} of ${info.systems} consoles found"
            }
            addLine(status)
            folder = ""
            entries = root
            // the games that were ticked and not finished the last time
            val saved = runCatching { ticks.load() }.getOrDefault(emptyMap())
            val again = consoles.filter { it.path in saved }
            restoring = again.size
            again.forEach { enqueue(Request.Choose(listOf(it), saved[it.path], restoring = true)) }
            compare()
        }
        val gamelists = mutableMapOf<String, Gamelist?>()
        fun gamelist(path: String) = gamelists.getOrPut(path) {
            runCatching {
                val bytes = java.io.ByteArrayOutputStream()
                volume.copy(path, bytes, TEXT_LIMIT)
                parseGamelist(bytes.toString("UTF-8").removePrefix("\uFEFF"))
            }.onFailure { record("Gamelist unreadable · $path · ${it.message}") }.getOrNull()
        }
        val drive = DriveIndex { if (it.isEmpty()) root else volume.list(it) }
        val lists = mutableMapOf<String, List<Game>>()
        fun gamesOf(console: Console) = lists.getOrPut(console.path) {
            val list = drive.entries(console.path).orEmpty()
            val known = console.gamelist?.let { "$it/gamelist.xml" }?.takeIf { drive.find(it)?.directory == false }?.let(::gamelist)
            groupGames(list, known) { name ->
                runCatching {
                    val bytes = java.io.ByteArrayOutputStream()
                    volume.copy("${console.path}/$name", bytes, 1L shl 20)
                    bytes.toString("UTF-8")
                }.getOrNull()
            }
        }
        fun files(path: String, entry: Entry, depth: Int = 0): List<DriveFile> {
            check(!stopCopy && !closing) { "Stopped." }
            check(depth <= 32) { "Too many folders in each other: $path" }
            val at = "$path/${entry.name}"
            return if (!entry.directory) listOf(DriveFile(at, entry.size))
            else volume.list(at).filter { usable(it.name) }.flatMap { files(at, it, depth + 1) }
        }
        var store: Pair<Uri?, Copied>? = null
        // each ROM folder has its own memory
        fun memory(): Copied {
            val tree = destination
            store?.takeIf { it.first == tree }?.let { return it.second }
            val name = if (tree == null) "downloads" else java.util.UUID.nameUUIDFromBytes(tree.toString().toByteArray()).toString()
            return Copied(app.noBackupFilesDir.resolve("copied-$name.tsv")).also { store = tree to it }
        }
        /** The games of a console that are on the device with all their files. */
        fun lookAt(target: Console): Map<String, List<DriveFile>> {
            check(!stopCopy && !closing) { "Stopped." }
            val tree = destination ?: return emptyMap()
            val mine = filesBelow(app.contentResolver, tree, homeOf(target))
            if (mine.isEmpty()) return emptyMap()
            val names = mine.keys.map { it.substringBefore('/') }.toSet()
            return gamesOf(target).filter { game -> game.entries.all { isSave(it.name) || it.name.lowercase() in names } }
                .associate { game -> game.key to game.entries.flatMap { files(target.path, it) } }
                .filterValues { isHere(it, target.path, mine) }
        }
        fun note(target: Console, found: Map<String, List<DriveFile>>, art: Int?) {
            val place = homeOf(target)
            if (found.isEmpty()) return memory().forget(place)
            found.values.flatten().forEach { memory().add(place + it.path.drop(target.path.length), it.bytes) }
            memory().tally(place, Tally(found.size, gamesOf(target).size, art))
        }
        /** Looks at the device after something was done, also after a stop. */
        suspend fun settle(block: suspend () -> Unit) {
            if (closing) return
            val stopped = stopCopy
            stopCopy = false
            try { block() }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { withContext(Dispatchers.Main) { addLine("Could not look at the device again · ${e.message}") } }
            finally { stopCopy = stopped }
        }
        fun themePlan(whole: Boolean): ThemePlan? {
            val tree = esDeFolder ?: return null
            val theme = pcTheme(consoles, drive) { path ->
                val bytes = java.io.ByteArrayOutputStream()
                volume.copy(path, bytes, 1L shl 20)
                bytes.toString("UTF-8")
            } ?: return null
            val source = theme.source ?: return ThemePlan(theme)
            val there = folderDocs(app.contentResolver, tree, "themes").orEmpty().any { it.directory && it.name.equals(theme.folder, true) }
            // reading every folder of a theme takes a while, so a finished one is remembered
            if (!whole && there && options.getString("theme", null) == "$tree ${theme.folder}") return ThemePlan(theme)
            val list = drive.entries(source).orEmpty().filter { usable(it.name) }.flatMap { files(source, it) }
            return planTheme(theme, list, if (there) filesBelow(app.contentResolver, tree, "themes/${theme.folder}") else emptyMap())
        }
        suspend fun lookAtTheme(whole: Boolean): ThemePlan? {
            val plan = themePlan(whole)
            val tree = esDeFolder
            if (plan != null) options.edit().run { if (plan.here) putString("theme", "$tree ${plan.theme.folder}") else remove("theme") }.apply()
            val short = if (plan == null) 0 else spaceShortage(plan.bytes, freeSpace(app, esDeCard))
            withContext(NonCancellable + Dispatchers.Main) {
                theme = plan
                themeShortage = short
            }
            return plan
        }
        for (request in queue) {
            if (closing) break
            try {
                when (request) {
                    is Request.Copy -> {
                        val left = mutableMapOf<String, Int>()
                        var done: Outcome? = null
                        try {
                            done = transfer(volume, request.batch, request.info, request.drop, ::gamelist, memory(), left)
                        } finally {
                            settle {
                                val all = request.batch.items + request.drop?.files.orEmpty()
                                val targets = all.mapNotNull { consoles.of(it.source) }.distinct()
                                val found = targets.associate { it.path to lookAt(it) }
                                targets.forEach { target ->
                                    note(target, found.getValue(target.path), left[target.name] ?: memory().tallies[homeOf(target).lowercase()]?.art)
                                }
                                val now = memory().tallies
                                withContext(Dispatchers.Main) {
                                    tallies = now
                                    installed = (installed + found).filterValues { it.isNotEmpty() }
                                    // until everything went well, the ticks still say what is wanted
                                    if (done is Outcome.Good) picks = installed
                                    parked.clear()
                                    preview = null
                                    saveTicks()
                                }
                            }
                        }
                        withContext(Dispatchers.Main) { flow.finished(checkNotNull(done)) }
                    }
                    is Request.Theme -> {
                        val plan = lookAtTheme(request.copy)
                        if (!request.copy) withContext(Dispatchers.Main) {
                            if (plan != null) addLine("Theme · ${plan.theme.folder} · " + when {
                                plan.missing -> "not on the drive"
                                plan.other -> "another version here"
                                plan.here -> "here already"
                                else -> "${plan.todo.size} files to copy · ${formatBytes(plan.bytes)}"
                            })
                        } else {
                            val done = try {
                                copyTheme(volume, checkNotNull(plan) { "The drive doesn't say which theme the PC uses." })
                            } finally {
                                settle { lookAtTheme(true) }
                            }
                            withContext(Dispatchers.Main) { flow.finished(done) }
                        }
                    }
                    is Request.Review -> reviewBatch(request.files, request.drop, drive, ::gamelist, volume, memory())
                    is Request.Compare -> {
                        val tree = destination
                        val remembered = memory()
                        withContext(Dispatchers.Main) { tallies = remembered.tallies }
                        val folders = if (tree == null) emptySet() else
                            folderDocs(app.contentResolver, tree, "").orEmpty().filter { it.directory }.map { it.name.lowercase() }.toSet()
                        val found = mutableMapOf<String, Map<String, List<DriveFile>>>()
                        for (target in consoles) {
                            val place = homeOf(target)
                            if (place.substringBefore('/').lowercase() !in folders) {
                                if (tree != null) remembered.forget(place)
                                continue
                            }
                            withContext(Dispatchers.Main) { status = "Looking at what is here already: ${target.title}" }
                            val here = lookAt(target)
                            if (here.isNotEmpty()) found[target.path] = here
                            // looking for artwork takes longer, so that is done once
                            val art = remembered.tallies[place.lowercase()]?.art ?: infoFor(here.values.flatten()
                                .map { Pick(it.path, place + it.path.drop(target.path.length), it.bytes) }, drive, ::gamelist)
                                ?.takeIf { artReady }?.artwork?.size
                            note(target, here, art)
                        }
                        val now = remembered.tallies
                        val sizes = found.keys.associateWith { lists.getValue(it).size }
                        withContext(Dispatchers.Main) {
                            adopt(found)
                            totals = totals + sizes
                            tallies = now
                            if (now.isNotEmpty()) addLine("On this device · " + now.entries.joinToString { (name, t) ->
                                "$name ${t.copied} of ${t.total}" + if ((t.art ?: 0) > 0) ", ${t.art} artwork files missing" else "" })
                        }
                    }
                    is Request.Choose -> for (console in request.consoles) {
                        withContext(Dispatchers.Main) { status = "Listing the games on the drive: ${console.title}" }
                        val list = gamesOf(console).filter { request.games == null || it.key in request.games }
                        val found = list.associate { game -> game.key to game.entries.flatMap { files(console.path, it) } }
                            .filterValues { it.isNotEmpty() }
                        withContext(Dispatchers.Main) {
                            setPicks(console.path, picks[console.path].orEmpty() + found)
                            if (request.games == null) totals = totals + (console.path to found.size)
                            if (found.isEmpty() && !request.restoring) problem = "No games in ${console.title}."
                        }
                    }
                    is Request.Open -> {
                        val list = gamesOf(request.console)
                        val tree = destination
                        val mine = if (tree == null) emptySet() else runCatching {
                            folderDocs(app.contentResolver, tree, homeOf(request.console)).orEmpty()
                                .map { it.name.lowercase() }.toSet()
                        }.getOrDefault(emptySet())
                        val place = homeOf(request.console)
                        val old = list.filter { memory().has(place, it) }.map { it.key }.toSet()
                        withContext(Dispatchers.Main) {
                            if (console == request.console) {
                                before = old
                                games = list
                                if (list.isNotEmpty() && request.console.path !in totals) totals = totals + (request.console.path to list.size)
                                here = mine
                            }
                            addLine("${request.console.name} · ${list.size} games")
                        }
                    }
                    is Request.Browse -> {
                        val list = if (request.path.isEmpty()) root else volume.list(request.path)
                        withContext(Dispatchers.Main) {
                            folder = request.path
                            entries = list
                        }
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val why = e.message ?: e.javaClass.simpleName
                withContext(Dispatchers.Main) {
                    addLine("Operation stopped · $why")
                    if (request.copies) flow.finished(when {
                        closing -> Outcome.Bad(listOf("The drive was disconnected.", "What was done already stays. Plug it in again to go on."))
                        stopCopy -> Outcome.Stopped
                        else -> Outcome.Bad(listOf(why))
                    }) else problem = if (stopCopy) "Stopped." else why
                }
            } finally {
                withContext(NonCancellable + Dispatchers.Main) {
                    copying = false
                    removing = false
                    if (request is Request.Compare) compared = true
                    queued--
                    if ((request as? Request.Choose)?.restoring == true && restoring > 0) restoring--
                    if (queued == 0) {
                        working = false
                        stopCopy = false
                    }
                }
            }
        }
    }

    /** What ES-DE on the PC knows about [items]. Null when there is no place for it. */
    private fun infoFor(items: List<Pick>, drive: DriveIndex, gamelist: (String) -> Gamelist?): InfoPlan? {
        val art = mediaFolder ?: esDeFolder
        if (destination == null || art == null || esDeFolder == null) return null
        val plan = planInfo(items, consoles, drive, gamelist) { folder ->
            val below = if (mediaFolder != null) folder else "downloaded_media/$folder"
            folderDocs(app.contentResolver, art, below).orEmpty().map { it.name.lowercase() }.toSet()
        }
        return if (artReady) plan else InfoPlan(plan.systems.map { it.copy(artwork = emptyList()) })
    }

    /** What to remove for the games in [drop]. [wanted]: the files of the ticked games. */
    private fun planRemoval(drop: Library, wanted: List<DriveFile>, drive: DriveIndex, gamelist: (String) -> Gamelist?): Removal? {
        val tree = destination ?: return null
        val media = mediaFolder ?: esDeFolder
        val keep = wanted.map { it.path.lowercase() }.toSet()
        val files = mutableListOf<Pick>()
        val art = mutableListOf<Artwork>()
        for (target in consoles.filter { it.path in drop }) {
            check(!stopCopy && !closing) { "Stopped." }
            val place = homeOf(target)
            val gone = ownFiles(drop.getValue(target.path).values.flatten(), target.path).filter { it.path.lowercase() !in keep }
                .map { Pick(it.path, place + it.path.drop(target.path.length), it.bytes) }
            files += gone
            if (media == null || !artReady) continue
            val names = gone.map { it.relative.lowercase() }.toSet()
            val others = filesBelow(app.contentResolver, tree, place).keys.filter { "$place/$it".lowercase() !in names } +
                wanted.filter { it.path.startsWith(target.path + "/", true) }.map { it.path.drop(target.path.length + 1) }
            val all = planInfo(gone, consoles, drive, gamelist) { emptySet() }.artwork
            val sizes = mutableMapOf<String, Map<String, Long>>()
            art += looseArt(all, others).filter { item ->
                val folder = item.relative.substringBeforeLast('/')
                sizes.getOrPut(folder) {
                    folderDocs(app.contentResolver, media, mediaPlace(folder)).orEmpty().filter { !it.directory }.associate { it.name.lowercase() to it.size }
                }[item.relative.substringAfterLast('/').lowercase()] == item.bytes
            }
        }
        return Removal(drop.values.sumOf { it.size }, files, art)
    }

    private fun mediaPlace(relative: String) = if (mediaFolder != null) relative else "downloaded_media/$relative"

    /** What copying [files] and removing [drop] would do. */
    private suspend fun reviewBatch(files: List<DriveFile>, drop: Library, drive: DriveIndex, gamelist: (String) -> Gamelist?,
                                    volume: NtfsVolume, remembered: Copied) {
        val tree = destination
        val found = mutableMapOf<String, Map<String, Doc>>()
        val here = installed.values.flatMap { it.values }.flatten().associate { it.path to it.bytes }
        val batch = if (files.isEmpty()) Batch(emptyList(), 0) else planBatch(files.map { it.path }, romFolder, pspSource, { relative ->
            check(!stopCopy && !closing) { "Stopped." }
            val folder = relative.substringBeforeLast('/', "")
            if (tree == null) null else found.getOrPut(folder.lowercase()) {
                folderDocs(app.contentResolver, tree, folder).orEmpty().associateBy { it.name.lowercase() }
            }[relative.substringAfterLast('/').lowercase()]?.size
        }) { here[it] ?: volume.size(it) }
        val free = freeSpace(app, selectedCard)
        val home = esDeFolder
        val moved = if (home == null) null else customMedia(readText(app.contentResolver, home, "settings/es_settings.xml").orEmpty())
        withContext(Dispatchers.Main) { movedMedia = moved }
        batch.same.forEach { remembered.add(it.relative, it.bytes) }
        val info = infoFor(batch.items, drive, gamelist)?.let { plan ->
            // only count the games ES-DE here doesn't know enough about
            InfoPlan(plan.systems.map { system ->
                val known = system.gamelist?.takeIf { system.described > 0 }?.let(gamelist)
                if (home == null || known == null) system else runCatching {
                    mergeGamelist(readText(app.contentResolver, home, "gamelists/${system.name}/gamelist.xml"), known, system.wanted)
                }.fold({ system.copy(described = it.added + it.completed) }, { system })
            })
        }
        val removal = if (drop.isEmpty()) null else planRemoval(drop, files, drive, gamelist)
        val freeForArt = freeSpace(app, artCard)
        val room = volumeSpace(app, selectedCard)
        withContext(Dispatchers.Main) {
            useOfflineApks = false
            previewInfo = info
            previewDrop = removal
            artSpace = freeForArt
            previewSpace = free
            space = room
            preview = batch
            addLine("Selection · ${batch.items.size} files · ${batch.todo.size} to copy · ${formatBytes(batch.bytes)}" +
                " · already here: ${batch.same.size} · different here: ${batch.kept.size} · free: ${free?.let(::formatBytes) ?: "unknown"}")
            if (removal != null) addLine("To remove · ${removal.games} games · ${removal.files.size} files · ${formatBytes(removal.bytes)}" +
                " · ${removal.art.size} artwork files · ${formatBytes(removal.artBytes)}")
            if (info != null) addLine("Game info · ${info.described} titles · ${info.artwork.size} artwork files · ${formatBytes(info.bytes)}")
        }
    }

    /** Removes the files of games that aren't wanted any more. Returns how many files are gone. */
    private suspend fun remove(plan: Removal, problems: MutableList<String>, going: () -> Boolean): Int {
        var gone = 0
        suspend fun all(tree: Uri, items: List<Pair<String, Long>>, roots: Set<String>) {
            val remover = Remover(app.contentResolver, tree)
            try {
                for ((index, item) in items.withIndex()) {
                    check(going()) { "Copy cancelled." }
                    if (problems.size >= 5) break
                    withContext(Dispatchers.Main) {
                        progress = index.toFloat() / items.size
                        status = "file ${index + 1} of ${items.size}"
                        current = item.first
                    }
                    try {
                        check(remover.remove(item.first, item.second)) { "it has changed, so it stays" }
                        gone++
                    } catch (e: Exception) { trouble(problems, going, item.first, e) }
                }
            } finally { roots.forEach { runCatching { remover.tidy(it) } } }
        }
        withContext(Dispatchers.Main) { removing = true }
        val places = plan.files.mapNotNull { consoles.of(it.source) }.map(::homeOf).toSet()
        all(checkNotNull(destination), plan.files.map { it.relative to it.bytes }, places)
        // media folders stay, also when they are empty
        (mediaFolder ?: esDeFolder)?.let { tree -> all(tree, plan.art.map { mediaPlace(it.relative) to it.bytes }, emptySet()) }
        withContext(Dispatchers.Main) {
            removing = false
            progress = 0f
            current = ""
            addLine("Removed · ${plan.games} games · $gone of ${plan.files.size + plan.art.size} files")
        }
        return gone
    }

    private suspend fun transfer(volume: NtfsVolume, batch: Batch, info: InfoPlan?, drop: Removal?, gamelist: (String) -> Gamelist?,
                                 remembered: Copied, left: MutableMap<String, Int>): Outcome {
        val job = currentCoroutineContext().job
        val going = { !stopCopy && !closing && job.isActive }
        var started = SystemClock.elapsedRealtime()
        val problems = mutableListOf<String>()
        var completed = 0L
        var next = 0L
        val tree = destination
        val card = selectedCard
        val todo = batch.todo
        val shelf = tree?.let { Shelf(app.contentResolver, it) }
        withContext(Dispatchers.Main) {
            addLine("Batch · ${todo.size} files · ${batch.bytes} bytes · " + if (tree == null) "Downloads" else "chosen folder")
        }
        if (info != null && artReady) info.systems.forEach { left[it.name] = if (withArt) it.artwork.size else 0 }
        try {
            // Check the whole batch first so a full card stops it before anything is written.
            requireSpace(batch.bytes, freeSpace(app, card)?.plus(freedBy(drop)))
            if (drop != null) {
                remove(drop, problems, going)
                requireSpace(batch.bytes, freeSpace(app, card))
                started = SystemClock.elapsedRealtime()
            }
            todo.forEachIndexed { index, pick ->
                check(going()) { "Copy cancelled." }
                withContext(Dispatchers.Main) { current = pick.relative }
                val result = importFile(app, volume, pick.source, tree = tree, card = card,
                    relative = pick.relative, planned = pick.bytes, shelf = shelf) { bytes, verify ->
                    check(going()) { "Copy cancelled." }
                    val now = SystemClock.elapsedRealtime()
                    if (now >= next || bytes == pick.bytes) {
                        next = now + 250
                        val stats = measure(batch.bytes, completed, pick.bytes, bytes, verify, now - started)
                        val text = "${formatBytes((batch.bytes * stats.fraction.toDouble()).toLong())} / ${formatBytes(batch.bytes)}" +
                            "   file ${index + 1} of ${todo.size}   ${formatBytes((stats.mibPerSecond * 1048576).toLong())}/s" +
                            stats.eta?.let { "   ETA ${duration(it)}" }.orEmpty()
                        viewModelScope.launch {
                            progress = stats.fraction
                            status = text
                        }
                    }
                }
                completed += pick.bytes
                remembered.add(pick.relative, pick.bytes)
                withContext(Dispatchers.Main) {
                    val missingApps = missing(listOf(pick))
                    if (missingApps.isNotEmpty()) {
                        imported = imported + missingApps.map { it.id }
                        interests.edit().putStringSet("imported", imported).apply()
                        offerAfterClose = true
                    }
                    addLine("File ${index + 1}/${todo.size} · $result")
                }
            }
            val told = if (info == null) "" else importInfo(volume, info, gamelist, problems, left, going)
            val pending = missing(batch.items)
            if (pending.isNotEmpty() && useOfflineApks) for (emulator in pending) {
                check(going()) { "Copy cancelled." }
                withContext(Dispatchers.Main) {
                    status = "Checking the drive for ${emulator.name}…"
                    current = emulator.filename
                }
                val message = try {
                    prepareApk(app, emulator, volume)
                    "${emulator.name} · verified APK available offline"
                } catch (e: Exception) {
                    "${emulator.name} · offline APK unavailable · ${e.message}"
                }
                withContext(Dispatchers.Main) { addLine(message) }
            }
            val copied = listOfNotNull(
                if (todo.isEmpty()) null else "${count(todo.size, "file")} copied and checked, ${formatBytes(completed)}.",
                if (drop == null) null else "${count(drop.games, "game")} removed, ${formatBytes(drop.bytes + drop.artBytes)}.",
            ).joinToString(" ").ifEmpty { "The games were here already." }
            val emulators = if (pending.isEmpty()) "" else " Close the drive to install ${pending.joinToString { it.name }}."
            withContext(Dispatchers.Main) { addLine("$copied$told$emulators · ${SystemClock.elapsedRealtime() - started} ms") }
            if (problems.isNotEmpty()) return Outcome.Partly(copied + told + emulators, problems)
            return Outcome.Good(copied + told + emulators)
        } finally {
            val room = volumeSpace(app, card)
            withContext(NonCancellable + Dispatchers.Main) {
                space = room
            }
        }
    }

    private suspend fun trouble(problems: MutableList<String>, going: () -> Boolean, what: String, e: Exception) {
        if (e is CancellationException) throw e
        check(going()) { "Copy cancelled." }
        problems += "$what: ${e.message ?: e.javaClass.simpleName}"
        withContext(Dispatchers.Main) { addLine("Not imported · ${problems.last()}") }
    }

    /** Many small files into ES-DE's folders. Goes on after a problem. Returns how many were copied. */
    private suspend fun copyFiles(volume: NtfsVolume, files: List<Artwork>, what: String, tree: Uri, card: String?,
                                  place: (Artwork) -> String, problems: MutableList<String>, going: () -> Boolean,
                                  copied: (Artwork) -> Unit = {}): Int {
        val shelf = Shelf(app.contentResolver, tree)
        val total = files.sumOf { it.bytes }
        val started = SystemClock.elapsedRealtime()
        var bytes = 0L
        var done = 0
        for ((index, item) in files.withIndex()) {
            check(going()) { "Copy cancelled." }
            // one cause usually stops all of them
            if (problems.size >= 5) break
            withContext(Dispatchers.Main) {
                // small pictures take their time per file, videos per byte
                val part = (index.toDouble() / files.size + bytes.toDouble() / maxOf(total, 1)) / 2
                val seconds = (SystemClock.elapsedRealtime() - started) / 1000.0
                progress = part.toFloat()
                status = "${formatBytes(bytes)} / ${formatBytes(total)}   $what ${index + 1} of ${files.size}" +
                    if (part > 0 && seconds >= 3) "   ETA ${duration((seconds / part - seconds).toLong())}" else ""
                current = item.relative
            }
            try {
                importFile(app, volume, item.source, tree = tree, card = card, relative = place(item), shelf = shelf) { _, _ ->
                    check(going()) { "Copy cancelled." }
                }
                done++
                copied(item)
            } catch (e: Exception) { trouble(problems, going, item.relative, e) }
            bytes += item.bytes
        }
        return done
    }

    /** The theme of the PC into ES-DE's folder. */
    private suspend fun copyTheme(volume: NtfsVolume, plan: ThemePlan): Outcome {
        val home = checkNotNull(esDeFolder) { "Choose the ES-DE folder first." }
        val name = plan.theme.title
        val job = currentCoroutineContext().job
        val going = { !stopCopy && !closing && job.isActive }
        if (plan.missing) return Outcome.Bad(listOf("$name isn't on this drive. Tick Themes in the Windows app and copy to the drive again."))
        if (plan.other) return Outcome.Bad(listOf("This device has another version of $name, so it was left as it is.",
            "To get the one from the PC, delete ES-DE/themes/${plan.theme.folder} on this device first."))
        requireSpace(plan.bytes, freeSpace(app, esDeCard))
        val problems = mutableListOf<String>()
        val done = copyFiles(volume, plan.todo, "theme file", home, esDeCard, { it.relative }, problems, going)
        withContext(Dispatchers.Main) { addLine("Theme · ${plan.theme.folder} · $done of ${plan.todo.size} files copied and checked") }
        if (problems.isNotEmpty()) return Outcome.Bad(problems + "What was copied stays. Get the theme again to add the rest.")
        return Outcome.Good((if (done == 0) "$name was here already." else "$name: ${count(done, "file")} copied and checked, ${formatBytes(plan.bytes)}.") +
            " Restart ES-DE and choose it there under UI Settings.", "Your theme is ready")
    }

    /** Titles into ES-DE's gamelists, then the artwork. A problem here never undoes the copied games. */
    private suspend fun importInfo(volume: NtfsVolume, plan: InfoPlan, gamelist: (String) -> Gamelist?,
                                   problems: MutableList<String>, left: MutableMap<String, Int>, going: () -> Boolean): String {
        val home = esDeFolder ?: return ""
        val resolver = app.contentResolver
        var titles = 0
        var art = 0
        if (withInfo) for (system in plan.systems.filter { it.described > 0 }) {
            check(going()) { "Copy cancelled." }
            withContext(Dispatchers.Main) {
                status = "Game info"
                current = system.name
            }
            try {
                val file = "gamelists/${system.name}/gamelist.xml"
                val known = checkNotNull(gamelist(checkNotNull(system.gamelist)))
                val merged = mergeGamelist(readText(resolver, home, file), known, system.wanted)
                if (merged.added + merged.completed > 0) replaceText(resolver, home, file, merged.text)
                titles += merged.added + merged.completed
                withContext(Dispatchers.Main) { addLine("Game info · ${system.name} · ${merged.added} added · ${merged.completed} completed") }
            } catch (e: Exception) { trouble(problems, going, "Game info for ${system.name}", e) }
        }
        if (withArt && plan.artwork.isNotEmpty()) try {
            requireSpace(plan.bytes, freeSpace(app, artCard))
            art = copyFiles(volume, plan.artwork, "artwork", mediaFolder ?: home, artCard,
                { mediaPlace(it.relative) }, problems, going) { item ->
                item.relative.substringBefore('/').let { name -> left[name]?.let { left[name] = it - 1 } }
            }
        } catch (e: Exception) { trouble(problems, going, "Artwork", e) }
        if (titles + art == 0) return ""
        return " ${count(titles, "title")} and ${count(art, "artwork file")} added. Restart ES-DE to see them."
    }

    private fun read(device: UsbDevice, exclusive: Boolean = false) {
        viewModelScope.launch {
            val queue = Channel<Request>(Channel.UNLIMITED)
            closing = false
            queued = 0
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
                problem = ""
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
                picks = emptyMap()
                installed = emptyMap()
                totals = emptyMap()
                compared = false
                parked.clear()
                console = null
                games = null
                here = emptySet()
                before = emptySet()
                restoring = 0
                preview = null
                theme = null
                consoles = emptyList()
                working = false
                copying = false
                busy = false
                refresh()
                checkSetup()
                // how a copy ended stays on the screen
                if (flow.screen !in setOf(Screen.DONE, Screen.MORE, Screen.FOLDERS, Screen.EMULATORS, Screen.LOG)) flow.home()
                if (offerAfterClose && needed.isNotEmpty() && flow.screen == Screen.HOME) flow.open(Screen.EMULATORS)
                offerAfterClose = false
            }
        }
    }
}
