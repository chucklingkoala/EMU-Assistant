package com.chucklingkoala.emuassistant

internal enum class FolderChoice { DOWNLOADS, PRIMARY, CARD }

internal fun classifyFolder(authority: String?, id: String, beforeUsb: Set<String>): FolderChoice {
    // Android 10's Downloads provider returns opaque IDs such as msd:25, not volume UUIDs.
    if (authority == "com.android.providers.downloads.documents" && id.isNotBlank()) {
        return FolderChoice.DOWNLOADS
    }
    require(authority == "com.android.externalstorage.documents") {
        "Choose a folder in Downloads, internal storage or a portable SD card."
    }
    val volume = id.substringBefore(':')
    require(id.substringAfter(':', "").isNotBlank()) { "Choose a subfolder." }
    if (volume == "primary") return FolderChoice.PRIMARY
    require(beforeUsb.any { it.equals(volume, true) }) {
        "Disconnect USB storage first, then choose a folder on the portable SD card."
    }
    return FolderChoice.CARD
}
