package com.chucklingkoala.emuassistant.usb

import org.junit.Assert.*
import org.junit.Test

class DestinationTest {
    @Test fun manifestPathsMatchWindowsDriveMirroring() {
        assertEquals("Games/ROMs/psx", mirrorPath("D:\\Games\\ROMs\\psx"))
        assertEquals("UNC/server/share/roms", mirrorPath("//server/share/roms"))
        for (path in listOf("D:/ROMs/../secret", "games", "D:/a:b", "", "D:/a//b")) {
            assertNull(mirrorPath(path))
        }
    }

    @Test fun onlySelectedPreexistingRemovableCardMayBeExempted() {
        assertTrue(knownCard("CARD", "card", setOf("CARD")))
        assertFalse(knownCard("USB", "USB", setOf("CARD")))
        assertFalse(knownCard("CARD", "USB", setOf("CARD")))
        assertFalse(knownCard(null, null, emptySet()))
    }
}
