package com.chucklingkoala.emuassistant

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import com.chucklingkoala.emuassistant.usb.Console
import com.chucklingkoala.emuassistant.usb.Entry
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class HandheldTest {
    @Test fun coloursAreThoseOfTheSharedDesign() {
        val text = File("../../shared/design/handheld.json").readText()
        val shared = Regex("\"(\\w+)\": \"#([0-9A-F]{6})\"").findAll(text).associate { it.groupValues[1] to it.groupValues[2] }
        val mine = with(Look) { mapOf("base" to BASE, "deep" to DEEP, "faint" to FAINT, "widget" to WIDGET, "active" to ACTIVE,
            "purple" to PURPLE, "blue" to BLUE, "accent" to ACCENT, "text" to TEXT, "warn" to WARN, "bad" to BAD, "good" to GOOD, "used" to USED) }
        assertEquals(shared, mine.mapValues { (_, c: Color) -> "%06X".format(c.toArgb() and 0xFFFFFF) })
    }

    @Test fun filesOfAGameBelongTogether() {
        val files = listOf("Alpha.cue", "Alpha (Track 1).bin", "Alpha (Track 2).bin", "Beta.bin", "Beta.cue", "Gamma.zip",
            "Disc 1.chd", "Disc 2.chd", "Delta.m3u", "systeminfo.txt", ".hidden").map { Entry(it, false, 10) } +
            listOf("Epsilon", "Zeta.m3u").map { Entry(it, true) }
        val known = parseGamelist("""<gameList><game><path>./Beta.bin</path><name>Beta!</name></game>
            <game><path>./Epsilon/disc.iso</path><name>Epsilon title</name></game>
            <game><path>./Zeta.m3u</path><name>Zeta title</name><favorite>true</favorite></game></gameList>""")
        val sheets = mapOf("Alpha.cue" to "FILE \"Alpha (Track 1).bin\" BINARY\n  TRACK 01\nFILE \"Alpha (Track 2).bin\" BINARY",
            "Beta.cue" to "FILE Beta.bin BINARY", "Delta.m3u" to "# list\r\n./Disc 1.chd\r\nDisc 2.chd\r\nMissing.chd")
        val games = groupGames(files, known, sheets::get).associateBy { it.key }
        assertEquals(setOf("Alpha.cue", "Beta.cue", "Gamma.zip", "Delta.m3u", "Epsilon", "Zeta.m3u"), games.keys)
        assertEquals(30L, games.getValue("Alpha.cue").bytes)
        assertEquals(setOf("Delta.m3u", "Disc 1.chd", "Disc 2.chd"), games.getValue("Delta.m3u").entries.map { it.name }.toSet())
        assertEquals(listOf("Beta!", "Epsilon title", "Zeta title", "Gamma.zip"),
            listOf("Beta.cue", "Epsilon", "Zeta.m3u", "Gamma.zip").map { games.getValue(it).title })
        assertNull(games.getValue("Epsilon").bytes)
    }

    @Test fun aFolderThatIsAGameGetsItsArtwork() {
        val tree = mapOf("" to listOf(Entry("media", true), Entry("lists", true)), "lists" to listOf(Entry("psx", true)),
            "lists/psx" to listOf(Entry("gamelist.xml", false, 1)), "media" to listOf(Entry("psx", true)),
            "media/psx" to listOf(Entry("covers", true)), "media/psx/covers" to listOf(Entry("Zeta.png", false, 5), Entry("other.png", false, 6)))
        val known = parseGamelist("<gameList><game><path>./Zeta.m3u</path><name>Z</name></game></gameList>")
        val plan = planInfo(listOf(Pick("r/psx/Zeta.m3u/disc 1.chd", "psx/Zeta.m3u/disc 1.chd", 1)),
            listOf(Console("psx", "PS1", "r/psx", "lists/psx", "media/psx")), DriveIndex { tree.getValue(it) }, { known }) { emptySet() }
        assertEquals(1, plan.described)
        assertEquals("psx/covers/Zeta.png", plan.artwork.single().relative)
        assertEquals(1, mergeGamelist(null, known, plan.systems.single().wanted).added)
    }

    @Test fun sortsAndFilters() {
        fun game(key: String, size: Long, meta: Meta?) = Game(key, listOf(Entry(key, false, size)), meta)
        val games = listOf(game("b", 3, Meta("Beta", 0.9f, true, 60)), game("a", 9, null), game("c", 5, Meta("Alpine", 0.6f, false, 7200)))
        fun keys(v: GamesView) = v.rows(games).joinToString("") { it.key }
        assertEquals("acb", keys(GamesView()))
        assertEquals("bca", keys(GamesView().nextSort()))
        assertEquals("cba", keys(GamesView(Sort.TIME)))
        assertEquals("acb", keys(GamesView(Sort.SIZE)))
        assertEquals("b", keys(GamesView().nextShow()))
        assertEquals("cb", keys(GamesView().nextRating()))
        assertEquals("a", keys(GamesView(show = Show.NEVER)))
        assertEquals(0, GamesView(rating = 90).nextRating().rating)
        assertEquals(listOf("", "1 min", "9 min", "2.0 h"), listOf(0L, 5L, 589L, 7200L).map(::playTime))
    }

    @Test fun lettersAreJumpedTo() {
        val titles = listOf("1942", "3D", "Alpha", "Axe", "Beta", "Doom")
        assertEquals(listOf(2, 4, 5, 5), listOf(0, 2, 4, 5).map { nextLetter(titles, it, true) })
        assertEquals(listOf(0, 0, 0, 2, 2, 4), titles.indices.map { nextLetter(titles, it, false) })
    }

    @Test fun cursorSkipsTitlesAndReachesTheButtons() {
        val head = { r: Int -> r == 0 || r == 3 }
        val c = Cursor().fix(6, 2, head)
        assertEquals(Cursor(1), c)
        assertEquals(Cursor(4), Cursor(2).go(Press.DOWN, 6, 2, 4, head))
        assertEquals(Cursor(1, 0), c.go(Press.UP, 6, 2, 4, head))
        assertEquals(Cursor(1, 1), Cursor(1, 0).go(Press.RIGHT, 6, 2, 4, head))
        assertEquals(Cursor(1), Cursor(1, 1).go(Press.DOWN, 6, 2, 4, head))
        assertEquals(Cursor(5), c.go(Press.PAGE_DOWN, 6, 2, 9, head))
        assertNull(c.go(Press.LEFT, 6, 2, 4, head))
        assertEquals(Cursor(0, 0), Cursor(7).fix(0, 2) { false })
        assertEquals(Cursor(0), Cursor(7).fix(0, 0) { false })
    }

    @Test fun arrowsGoToTheButtonBeside() {
        fun b(x: Float, y: Float, w: Float) = Box4(x, y, x + w, y + 40)
        val all = listOf(b(0f, 0f, 600f), b(0f, 100f, 600f), b(0f, 150f, 120f), b(130f, 150f, 120f), b(260f, 150f, 120f))
        assertEquals(listOf(1, 2), listOf(0, 1).map { beside(all, it, Press.DOWN) })
        assertEquals(listOf(3, 4, 4), listOf(2, 3, 4).map { beside(all, it, Press.RIGHT) })
        assertEquals(listOf(3, 0), listOf(4, 1).map { beside(all, it, Press.LEFT).takeIf { n -> n != 1 } ?: 0 })
        assertEquals(1 to 0, beside(all, 4, Press.UP) to beside(all, 0, Press.UP))
    }

    @Test fun oneBackNeverStopsACopy() {
        val flow = Flow()
        flow.open(Screen.CONSOLES)
        flow.open(Screen.GAMES)
        flow.back()
        assertEquals(Screen.CONSOLES, flow.screen)
        flow.working()
        flow.back()
        assertEquals(Screen.WORKING to true, flow.screen to flow.askStop)
        flow.back()
        assertEquals(Screen.WORKING to false, flow.screen to flow.askStop)
        flow.finished(Outcome.Stopped)
        assertEquals(Screen.DONE, flow.screen)
        flow.back()
        assertEquals(Screen.HOME, flow.screen)
    }
}
