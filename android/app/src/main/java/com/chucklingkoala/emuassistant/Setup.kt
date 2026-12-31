package com.chucklingkoala.emuassistant

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.DocumentsContract as Docs
import android.provider.DocumentsContract.Document as Doc

internal const val ES_DE = "org.es_de.frontend"
internal const val PPSSPP = "org.ppsspp.ppsspp"
internal const val GOLD = "org.ppsspp.ppssppgold"
internal data class InstalledApp(val id: String, val version: String)

internal fun Context.installed(vararg packages: String): InstalledApp? {
    for (id in packages) {
        try {
            val pkg = packageManager.getPackageInfo(id, 0)
            if (pkg.applicationInfo?.enabled == true) return InstalledApp(id, pkg.versionName.orEmpty())
        } catch (_: PackageManager.NameNotFoundException) {
            continue
        }
    }
    return null
}

internal fun pspImage(name: String) = name.substringAfterLast('.', "").lowercase() in
    setOf("iso", "cso", "chd", "pbp")

internal fun pspRelative(path: String, pspRoot: String?): String? {
    if (pspRoot.isNullOrBlank() || !path.startsWith("$pspRoot/", true)) return null
    return "psp/" + path.drop(pspRoot.length + 1)
}

/** What Android and ES-DE leave to the user before PSP games start from ES-DE. */
internal fun pspSteps(installed: Boolean, images: Int): String? = if (!installed || images == 0) null else
    "PSP games: open PPSSPP once and use Browse to allow the psp folder. In ES-DE, under Other settings, Alternative emulators, choose PPSSPP (Standalone)."

internal enum class Slot(val key: String) { ROMS("rom"), MEDIA("media"), ES_DE("esde") }

internal class FolderStore(private val context: Context) {
    private val prefs = context.getSharedPreferences("library", Context.MODE_PRIVATE)
    private val resolver = context.contentResolver
    private val access = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    fun get(slot: Slot): Uri? = prefs.getString(slot.key, null)?.let(Uri::parse)

    fun save(slot: Slot, uri: Uri?) {
        val old = get(slot)
        val others = Slot.entries.filter { it != slot }.mapNotNull(::get)
        if (uri != null) {
            require(uri !in others) { "Choose a separate folder for this." }
            resolver.takePersistableUriPermission(uri, access)
        }
        prefs.edit().putString(slot.key, uri?.toString()).apply()
        if (old != null && old != uri && old !in others) {
            runCatching { resolver.releasePersistableUriPermission(old, access) }
        }
    }

    fun hasGrant(uri: Uri) = resolver.persistedUriPermissions.any {
        it.uri == uri && it.isReadPermission && it.isWritePermission
    }

    fun initial(slot: Slot, cards: Set<String>): Uri? {
        get(slot)?.let { return it }
        val id = when (slot) {
            Slot.ES_DE -> "primary:ES-DE"
            Slot.MEDIA -> "primary:ES-DE/downloaded_media"
            Slot.ROMS -> cards.singleOrNull()?.let { "$it:_EMU" } ?: return null
        }
        return Docs.buildDocumentUri("com.android.externalstorage.documents", id)
    }

    // Only inspect existing directories. An import creates the psp folder if needed.
    fun countImages(tree: Uri): Int {
        check(hasGrant(tree)) { "Choose the ROM folder again to restore access." }
        val root = Docs.getTreeDocumentId(tree)
        val pending = ArrayDeque<String>()
        pending.add(root)
        val seen = mutableSetOf<String>()
        var count = 0
        while (pending.isNotEmpty()) {
            val id = pending.removeFirst()
            if (!seen.add(id)) continue
            check(seen.size <= 512) { "PSP folder scan limit reached." }
            val children = Docs.buildChildDocumentsUriUsingTree(tree, id)
            val columns = arrayOf(Doc.COLUMN_DOCUMENT_ID, Doc.COLUMN_DISPLAY_NAME, Doc.COLUMN_MIME_TYPE)
            checkNotNull(resolver.query(children, columns, null, null, null)) {
                "ROM folder unavailable. Check the card or choose the folder again."
            }.use { cursor ->
                while (cursor.moveToNext()) {
                    val name = cursor.getString(1) ?: continue
                    if (cursor.getString(2) == Doc.MIME_TYPE_DIR) {
                        if (id != root || name.equals("psp", true)) pending.add(cursor.getString(0))
                    } else if (id != root && pspImage(name)) count++
                }
            }
        }
        return count
    }
}
