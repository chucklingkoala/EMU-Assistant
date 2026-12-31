package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Test

class ManageTest {
    private fun files(vararg names: String) = names.map { DriveFile("EMU/psx/$it", 10) }
    private fun library(vararg keys: String): Library = mapOf("EMU/psx" to keys.associateWith { files(it) })

    @Test fun aGameIsHereWithAllItsFiles() {
        val game = files("A.cue", "a.bin", "A.srm")
        assertTrue(isHere(game, "EMU/psx", mapOf("a.cue" to 10L, "a.bin" to 10L)))
        // a save that was played on doesn't make it another game
        assertTrue(isHere(game, "EMU/psx", mapOf("a.cue" to 10L, "a.bin" to 10L, "a.srm" to 99L)))
        assertFalse(isHere(game, "EMU/psx", mapOf("a.cue" to 10L)))
        assertFalse(isHere(game, "EMU/psx", mapOf("a.cue" to 10L, "a.bin" to 11L)))
        assertFalse(isHere(files("A.srm"), "EMU/psx", mapOf("a.srm" to 10L)))
        assertFalse(isHere(emptyList(), "EMU/psx", emptyMap()))
    }

    @Test fun savesAreNeverRemoved() {
        for (save in listOf("Game.srm", "Game.SAV", "Game.state", "Game.state3", "Game.state.auto", "Game.m3u/saves/x.bin", "SAVEDATA/a/b.png", "vmu_save_A1.bin"))
            assertTrue(save, isSave(save))
        for (rom in listOf("Game.zip", "Save the World.iso", "State of Emergency.chd", "United States.m3u/disc 1.chd")) assertFalse(rom, isSave(rom))
        assertEquals(listOf("EMU/psx/A.cue"), ownFiles(files("A.cue", "A.mcr"), "EMU/psx").map { it.path })
        // a folder above the consoles can have any name
        assertEquals(1, ownFiles(listOf(DriveFile("saves/psx/A.cue", 1)), "saves/psx").size)
    }

    @Test fun ticksFollowTheDevice() {
        // the first look: what is here gets ticked, next to what was ticked before and isn't here yet
        val first = ticksFor(library("new"), emptyMap(), library("a", "b"))
        assertEquals(setOf("new", "a", "b"), first.getValue("EMU/psx").keys)
        assertEquals(setOf("new"), without(first, library("a", "b")).getValue("EMU/psx").keys)
        assertTrue(without(library("a", "b"), first).isEmpty())
        // unticking is what removes
        assertEquals(setOf("b"), without(library("a", "b"), library("a", "new")).getValue("EMU/psx").keys)
        // a game that was deleted elsewhere loses its tick instead of being copied again
        assertEquals(setOf("new", "a"), ticksFor(first, library("a", "b"), library("a")).getValue("EMU/psx").keys)
        // another folder without any of the games
        assertEquals(setOf("new"), ticksFor(first, library("a", "b"), emptyMap()).getValue("EMU/psx").keys)
        assertTrue(ticksFor(library("a"), library("a"), emptyMap()).isEmpty())
    }

    @Test fun artworkThatAnotherGameUsesStays() {
        val art = listOf("covers/A.png", "videos/A.mp4", "covers/B.png", "covers/C.jpg").map { Artwork("m/$it", "psx/$it", 1) }
        fun left(vararg others: String) = looseArt(art, others.toList()).map { it.relative.substringAfterLast('/') }
        assertEquals(4, left().size)
        assertEquals(listOf("B.png", "C.jpg"), left("a.chd"))
        assertEquals(listOf("A.png", "A.mp4", "C.jpg"), left("B.m3u/disc 1.chd"))
        // the save that stays needs no artwork
        assertEquals(4, left("A.srm").size)
    }
}
