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

internal fun setupSteps(es: Boolean, psp: Boolean, folder: Boolean, images: Int): String = when {
    !es -> "Install ES-DE for Android."
    !psp -> "Install PPSSPP to play PSP games."
    !folder -> "Choose the same ROM root as ES-DE, one level above psp."
    images == 0 -> "Import a PSP game using Open drive → PSP."
    else -> "Use Browse in PPSSPP to allow the psp folder. In ES-DE choose PPSSPP (Standalone) for PSP."
}

internal class FolderStore(private val context: Context) {
    private val prefs = context.getSharedPreferences("library", Context.MODE_PRIVATE)
    private val resolver = context.contentResolver
    private val access = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    fun get(media: Boolean): Uri? = prefs.getString(if (media) "media" else "rom", null)?.let(Uri::parse)

    fun save(media: Boolean, uri: Uri?) {
        val old = get(media)
        if (uri != null) {
            require(uri != get(!media)) { "Choose separate ROM and media folders." }
            resolver.takePersistableUriPermission(uri, access)
        }
        prefs.edit().putString(if (media) "media" else "rom", uri?.toString()).apply()
        if (old != null && old != uri && old != get(!media)) {
            runCatching { resolver.releasePersistableUriPermission(old, access) }
        }
    }

    fun hasGrant(uri: Uri) = resolver.persistedUriPermissions.any {
        it.uri == uri && it.isReadPermission && it.isWritePermission
    }

    fun initial(media: Boolean, cards: Set<String>): Uri? {
        get(media)?.let { return it }
        val id = if (media) "primary:ES-DE/downloaded_media" else
            cards.singleOrNull()?.let { "$it:_EMU" } ?: return null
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
