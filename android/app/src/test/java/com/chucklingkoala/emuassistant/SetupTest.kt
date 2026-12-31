package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Test

class SetupTest {
    @Test fun setupDistinguishesMissingAppsFolderAndGames() {
        assertNull(pspSteps(false, 1))
        assertNull(pspSteps(true, 0))
        assertTrue(pspSteps(true, 1)!!.contains("Browse"))
    }

    @Test fun mapsOnlyTheManifestPspDirectory() {
        val paths = listOf("G/Custom/PSP/sub/Game.ISO", "G/Custom/PSP2/game.chd")
        val batch = planBatch(paths, "G", "g/custom/psp") { 1234 }
        assertEquals(listOf("psp/sub/Game.ISO", "Custom/PSP2/game.chd"), batch.items.map { it.relative })
        assertThrows(IllegalArgumentException::class.java) {
            planBatch(listOf("G/PSP/../escape"), "G", "G/PSP") { 0 }
        }
        assertTrue(pspImage("Game.ISO"))
        assertFalse(pspImage("systeminfo.txt"))
        assertFalse(pspImage("Game.iso.part"))
    }
}
