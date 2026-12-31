package com.chucklingkoala.emuassistant

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.os.storage.StorageManager
import android.provider.DocumentsContract as Docs
import android.provider.MediaStore
import java.util.UUID

internal const val TEXT_LIMIT = 32L * 1024 * 1024
private const val SPACE_RESERVE = 64L * 1024 * 1024

/** Bytes missing for a copy that leaves a small reserve. Unknown free space never blocks a copy. */
internal fun spaceShortage(needed: Long, free: Long?): Long =
    if (free == null) 0 else (needed - (free - SPACE_RESERVE).coerceAtLeast(0)).coerceAtLeast(0)

internal data class Space(val total: Long, val free: Long)

/** The selected card, or shared internal storage when [card] is null. Null if unknown. */
internal fun volumeSpace(context: Context, card: String?): Space? {
    val directory = if (card == null) Environment.getExternalStorageDirectory() else {
        // Folder grants carry no capacity. The app's own directory on the same volume does.
        val storage = context.getSystemService(StorageManager::class.java)
        context.getExternalFilesDirs(null).filterNotNull().firstOrNull {
            storage?.getStorageVolume(it)?.uuid.equals(card, true)
        }
    }
    // A volume that cannot be read reports zero for its total size too.
    return directory?.takeIf { it.totalSpace > 0 }?.let { Space(it.totalSpace, it.usableSpace) }
}

internal fun freeSpace(context: Context, card: String?) = volumeSpace(context, card)?.free

internal fun requireSpace(needed: Long, free: Long?) {
    val short = spaceShortage(needed, free)
    check(short == 0L) { "Not enough space at the destination. Free up ${formatBytes(short)} more." }
}

internal class PendingFile(val uri: Uri, val publish: () -> Unit)

internal class Doc(val uri: Uri, val name: String, val directory: Boolean, val size: Long)

private fun children(resolver: ContentResolver, tree: Uri, parent: Uri): List<Doc> {
    val list = Docs.buildChildDocumentsUriUsingTree(tree, Docs.getDocumentId(parent))
    val columns = arrayOf(Docs.Document.COLUMN_DOCUMENT_ID, Docs.Document.COLUMN_DISPLAY_NAME,
        Docs.Document.COLUMN_MIME_TYPE, Docs.Document.COLUMN_SIZE)
    return checkNotNull(resolver.query(list, columns, null, null, null)) { "Folder unavailable." }.use { cursor ->
        buildList {
            while (cursor.moveToNext()) add(Doc(Docs.buildDocumentUriUsingTree(tree, cursor.getString(0)),
                cursor.getString(1).orEmpty(), cursor.getString(2) == Docs.Document.MIME_TYPE_DIR, cursor.getLong(3)))
        }
    }
}

private fun child(resolver: ContentResolver, tree: Uri, parent: Uri, name: String) =
    children(resolver, tree, parent).firstOrNull { it.name.equals(name, true) }

private fun rootOf(tree: Uri) = Docs.buildDocumentUriUsingTree(tree, Docs.getTreeDocumentId(tree))

/** What is in a folder below [tree]. Null when there is no such folder. */
internal fun folderDocs(resolver: ContentResolver, tree: Uri, relative: String): List<Doc>? {
    var parent = rootOf(tree)
    for (name in relative.split('/').filter { it.isNotEmpty() }) {
        parent = child(resolver, tree, parent, name)?.takeIf { it.directory }?.uri ?: return null
    }
    return children(resolver, tree, parent)
}

/** The sizes of all files below a folder, by their lowercase path in it. */
internal fun filesBelow(resolver: ContentResolver, tree: Uri, relative: String): Map<String, Long> {
    val out = mutableMapOf<String, Long>()
    fun walk(list: List<Doc>, prefix: String, depth: Int) {
        for (doc in list) when {
            !usable(doc.name) -> {}
            !doc.directory -> out[(prefix + doc.name).lowercase()] = doc.size
            depth < 16 -> walk(children(resolver, tree, doc.uri), "$prefix${doc.name}/", depth + 1)
        }
    }
    walk(folderDocs(resolver, tree, relative).orEmpty(), "", 0)
    return out
}

private fun makeFolder(resolver: ContentResolver, tree: Uri, relative: String): Uri {
    var parent = rootOf(tree)
    for (name in relative.split('/').filter { it.isNotEmpty() }) {
        val there = child(resolver, tree, parent, name)
        check(there?.directory != false) { "A file is in the way of the folder $name." }
        parent = there?.uri ?: checkNotNull(
            Docs.createDocument(resolver, parent, Docs.Document.MIME_TYPE_DIR, name)
        ) { "Could not create destination folder." }
    }
    return parent
}

internal fun readText(resolver: ContentResolver, tree: Uri, relative: String): String? {
    val doc = folderDocs(resolver, tree, relative.substringBeforeLast('/', ""))
        ?.firstOrNull { !it.directory && it.name.equals(relative.substringAfterLast('/'), true) } ?: return null
    check(doc.size <= TEXT_LIMIT) { "${doc.name} is too large." }
    return checkNotNull(resolver.openInputStream(doc.uri)).use { it.readBytes() }.toString(Charsets.UTF_8).removePrefix("\uFEFF")
}

/** Writes and checks a new file first, then swaps it in. The old one is kept as `<name>.bak`. */
internal fun replaceText(resolver: ContentResolver, tree: Uri, relative: String, text: String) {
    val name = relative.substringAfterLast('/')
    val parent = makeFolder(resolver, tree, relative.substringBeforeLast('/', ""))
    val bytes = text.toByteArray()
    val fresh = checkNotNull(Docs.createDocument(resolver, parent, "application/octet-stream",
        "emu-${UUID.randomUUID()}.part")) { "Cannot create temporary file." }
    try {
        checkNotNull(resolver.openOutputStream(fresh)).use { it.write(bytes) }
        check(checkNotNull(resolver.openInputStream(fresh)).use { it.readBytes() }.contentEquals(bytes)) { "Verification failed." }
        val old = child(resolver, tree, parent, name)
        if (old != null) child(resolver, tree, parent, "$name.bak")?.let { check(Docs.deleteDocument(resolver, it.uri)) }
        val backup = old?.let { checkNotNull(Docs.renameDocument(resolver, it.uri, "$name.bak")) { "Could not back up $name." } }
        try {
            checkNotNull(Docs.renameDocument(resolver, fresh, name)) { "Could not save $name." }
        } catch (e: Exception) {
            if (backup != null) Docs.renameDocument(resolver, backup, name)
            throw e
        }
    } catch (e: Exception) {
        runCatching { Docs.deleteDocument(resolver, fresh) }
        throw e
    }
}

/** Removes files, each only while it still has the size it was looked up with. */
internal class Remover(private val resolver: ContentResolver, private val tree: Uri) {
    private val folders = mutableMapOf<String, List<Doc>>()
    private val touched = mutableSetOf<String>()

    /** False when the file changed, so it stays. */
    fun remove(relative: String, bytes: Long): Boolean {
        val folder = relative.substringBeforeLast('/', "")
        val doc = folders.getOrPut(folder.lowercase()) { folderDocs(resolver, tree, folder).orEmpty() }
            .firstOrNull { !it.directory && it.name.equals(relative.substringAfterLast('/'), true) } ?: return true
        if (doc.size != bytes) return false
        check(Docs.deleteDocument(resolver, doc.uri)) { "Android could not remove it." }
        touched += folder
        return true
    }

    /** Removes the folders this left empty, but nothing at or above [root], such as a console's folder. */
    fun tidy(root: String) {
        val below = touched.filter { it.startsWith("$root/", true) }
        val all = below.flatMap { folder -> folder.indices.filter { it > root.length && folder[it] == '/' }.map { folder.substring(0, it) } + folder }
        for (folder in all.distinct().sortedByDescending { path -> path.count { it == '/' } }) {
            // Android removes a folder with everything in it, so look again right before
            if (folderDocs(resolver, tree, folder)?.isEmpty() != true) continue
            folderDocs(resolver, tree, folder.substringBeforeLast('/')).orEmpty()
                .firstOrNull { it.directory && it.name.equals(folder.substringAfterLast('/'), true) }
                ?.let { Docs.deleteDocument(resolver, it.uri) }
        }
    }
}

/** Remembers the folders of one copy. Listing a folder again for each of its files gets slow. */
internal class Shelf(private val resolver: ContentResolver, private val tree: Uri) {
    class Folder(val uri: Uri, val names: MutableSet<String>)
    private val folders = mutableMapOf<String, Folder>()

    fun folder(relative: String) = folders.getOrPut(relative.lowercase()) {
        val uri = makeFolder(resolver, tree, relative)
        Folder(uri, children(resolver, tree, uri).mapTo(mutableSetOf()) { it.name.lowercase() })
    }
}

internal fun stageFile(resolver: ContentResolver, tree: Uri?, relative: String, shelf: Shelf? = null): PendingFile {
    val name = relative.substringAfterLast('/')
    if (tree == null) {
        val directory = relative.substringBeforeLast('/', "")
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.RELATIVE_PATH,
                "${Environment.DIRECTORY_DOWNLOADS}/EMU Assistant/" + if (directory.isEmpty()) "" else "$directory/")
            put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = checkNotNull(resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)) {
            "Cannot create download."
        }
        return PendingFile(uri) {
            val update = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
            check(resolver.update(uri, update, null, null) == 1) { "Could not publish verified file." }
        }
    }

    val folder = (shelf ?: Shelf(resolver, tree)).folder(relative.substringBeforeLast('/', ""))
    check(name.lowercase() !in folder.names) { "Destination already exists." }
    val temporary = checkNotNull(Docs.createDocument(resolver, folder.uri, "application/octet-stream",
        "emu-${UUID.randomUUID()}.part")) { "Cannot create temporary file." }
    return PendingFile(temporary) {
        val saved = checkNotNull(Docs.renameDocument(resolver, temporary, name)) { "Provider could not rename verified file." }
        // Android never replaces a file that appeared meanwhile. It picks another name, such as "game (1).zip".
        if (saved.authority == "com.android.externalstorage.documents" &&
            !Docs.getDocumentId(saved).substringAfterLast('/').equals(name, true)) {
            Docs.deleteDocument(resolver, saved)
            error("Destination already exists.")
        }
        folder.names += name.lowercase()
    }
}

internal fun discard(resolver: ContentResolver, uri: Uri, custom: Boolean) {
    if (custom) check(Docs.deleteDocument(resolver, uri))
    else check(resolver.delete(uri, null, null) == 1)
}
