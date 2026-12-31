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

private const val SPACE_RESERVE = 64L * 1024 * 1024

/** Bytes missing for a copy that leaves a small reserve. Unknown free space never blocks a copy. */
internal fun spaceShortage(needed: Long, free: Long?): Long =
    if (free == null) 0 else (needed - (free - SPACE_RESERVE).coerceAtLeast(0)).coerceAtLeast(0)

/** Free bytes on the selected card, or on shared internal storage when [card] is null. Null if unknown. */
internal fun freeSpace(context: Context, card: String?): Long? {
    val directory = if (card == null) Environment.getExternalStorageDirectory() else {
        // Folder grants carry no capacity. The app's own directory on the same volume does.
        val storage = context.getSystemService(StorageManager::class.java)
        context.getExternalFilesDirs(null).filterNotNull().firstOrNull {
            storage?.getStorageVolume(it)?.uuid.equals(card, true)
        }
    }
    // A volume that cannot be read reports zero for its total size too.
    return directory?.takeIf { it.totalSpace > 0 }?.usableSpace
}

internal fun requireSpace(needed: Long, free: Long?) {
    val short = spaceShortage(needed, free)
    check(short == 0L) { "Not enough space at the destination. Free up ${formatBytes(short)} more." }
}

internal class PendingFile(val uri: Uri, val publish: () -> Unit)

internal fun stageFile(resolver: ContentResolver, tree: Uri?, relative: String): PendingFile {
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

    fun child(parent: Uri, wanted: String): Uri? {
        val list = Docs.buildChildDocumentsUriUsingTree(tree, Docs.getDocumentId(parent))
        val columns = arrayOf(Docs.Document.COLUMN_DOCUMENT_ID, Docs.Document.COLUMN_DISPLAY_NAME,
            Docs.Document.COLUMN_MIME_TYPE)
        checkNotNull(resolver.query(list, columns, null, null, null)).use { cursor ->
            while (cursor.moveToNext()) {
                if (cursor.getString(1).equals(wanted, true)) {
                    check(cursor.getString(2) == Docs.Document.MIME_TYPE_DIR) {
                        "Destination file already exists. Choose a different folder."
                    }
                    return Docs.buildDocumentUriUsingTree(tree, cursor.getString(0))
                }
            }
        }
        return null
    }

    var parent = Docs.buildDocumentUriUsingTree(tree, Docs.getTreeDocumentId(tree))
    relative.split('/').dropLast(1).forEach { folder ->
        parent = child(parent, folder) ?: checkNotNull(
            Docs.createDocument(resolver, parent, Docs.Document.MIME_TYPE_DIR, folder)
        ) { "Could not create destination folder." }
    }
    check(child(parent, name) == null) { "Destination already exists." }
    val temporary = checkNotNull(Docs.createDocument(resolver, parent, "application/octet-stream",
        "emu-${UUID.randomUUID()}.part")) { "Cannot create temporary file." }
    return PendingFile(temporary) {
        check(child(parent, name) == null) { "Destination already exists." }
        checkNotNull(Docs.renameDocument(resolver, temporary, name)) { "Provider could not rename verified file." }
    }
}

internal fun discard(resolver: ContentResolver, uri: Uri, custom: Boolean) {
    if (custom) check(Docs.deleteDocument(resolver, uri))
    else check(resolver.delete(uri, null, null) == 1)
}
