package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Test

class SetupTest {
    @Test fun setupDistinguishesMissingAppsFolderAndGames() {
        assertTrue(setupSteps(false, true, true, 1).contains("Install ES-DE"))
        assertTrue(setupSteps(true, false, true, 1).contains("Install PPSSPP"))
        assertTrue(setupSteps(true, true, false, 0).contains("ROM root"))
        assertTrue(setupSteps(true, true, true, 0).contains("Import"))
        assertTrue(setupSteps(true, true, true, 1).contains("Browse"))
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
