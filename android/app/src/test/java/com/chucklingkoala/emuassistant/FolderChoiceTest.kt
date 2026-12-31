package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Test

class FolderChoiceTest {
    private val external = "com.android.externalstorage.documents"
    private val downloads = "com.android.providers.downloads.documents"

    @Test fun odinDownloadsIdNeedsNoRemovableVolume() {
        assertEquals(FolderChoice.DOWNLOADS, classifyFolder(downloads, "msd:25", emptySet()))
        assertEquals(FolderChoice.DOWNLOADS, classifyFolder(downloads, "downloads", emptySet()))
        assertEquals(FolderChoice.PRIMARY, classifyFolder(external, "primary:ROMs", emptySet()))
    }

    @Test fun onlyKnownCardCanBecomeRemovableDestination() {
        assertEquals(FolderChoice.CARD, classifyFolder(external, "ABCD-1234:ROMs", setOf("abcd-1234")))
        assertThrows(IllegalArgumentException::class.java) { classifyFolder(external, "USB:ROMs", emptySet()) }
        assertThrows(IllegalArgumentException::class.java) { classifyFolder(external, "primary:", emptySet()) }
        assertThrows(IllegalArgumentException::class.java) { classifyFolder("other", "msd:25", emptySet()) }
    }
}
