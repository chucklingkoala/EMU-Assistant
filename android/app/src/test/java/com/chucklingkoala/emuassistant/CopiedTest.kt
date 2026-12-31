package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Entry
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class CopiedTest {
    @get:Rule val folder = TemporaryFolder()
    private fun game(vararg entries: Entry) = Game(entries[0].name, entries.toList(), null)

    @Test fun remembersFilesAcrossRestarts() {
        val file = folder.root.resolve("copied.tsv")
        Copied(file).run {
            add("PSX/Alpha.cue", 1)
            add("psx/Alpha.bin", 2)
            add("psx/Zeta.m3u/disc 1.chd", 3)
            tally("PSX", Tally(1, 3, null))
            tally("psx", Tally(2, 3, 40))
        }
        // a copy that was cut off can leave half a line
        file.appendText("file\t12")
        val again = Copied(file)
        assertTrue(again.has("psx", game(Entry("Alpha.cue", false), Entry("Alpha.bin", false))))
        assertTrue(again.has("psx", game(Entry("Zeta.m3u", true))))
        assertFalse(again.has("psx", game(Entry("Alpha.cue", false), Entry("Alpha 2.bin", false))))
        assertFalse(again.has("psx", game(Entry("Zeta", true))))
        assertEquals(mapOf("psx" to Tally(2, 3, 40)), again.tallies)
    }

    @Test fun theSameThingIsWrittenOnce() {
        val file = folder.root.resolve("copied.tsv")
        repeat(2) { Copied(file).run { add("snes/a.zip", 5); tally("snes", Tally(1, 1, 0)) } }
        assertEquals(2, file.readLines().size)
    }

    @Test fun aRemovedGameIsStillKnown() {
        val file = folder.root.resolve("copied.tsv")
        Copied(file).run {
            for (name in listOf("nes", "nes2")) { add("$name/a.zip", 5); tally(name, Tally(1, 1, 0)) }
            repeat(2) { forget("NES") }
        }
        assertEquals(1, file.readLines().count { it.startsWith("gone") })
        val again = Copied(file)
        assertEquals(setOf("nes2"), again.tallies.keys)
        assertTrue(again.has("nes", game(Entry("a.zip", false))))
    }

    @Test fun ticksComeBack() {
        val file = folder.root.resolve("ticked.tsv")
        assertTrue(Ticks(file).load().isEmpty())
        val ticks = mapOf("EMU/snes" to setOf("a.zip", "b [!].zip"), "EMU/n64" to setOf("c.z64"))
        Ticks(file).save(ticks)
        assertEquals(ticks, Ticks(file).load())
        Ticks(file).save(emptyMap())
        assertTrue(Ticks(file).load().isEmpty())
    }

    @Test fun showsOnlyWhatIsNew() {
        val games = listOf(game(Entry("a", false)), game(Entry("b", false)))
        assertEquals(listOf("b"), GamesView(show = Show.NEW).rows(games, setOf("a")).map { it.key })
        assertEquals(listOf("a"), GamesView(show = Show.HERE).rows(games, here = setOf("a")).map { it.key })
    }
}
