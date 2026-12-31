package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Console
import com.chucklingkoala.emuassistant.usb.Entry
import org.junit.Assert.*
import org.junit.Test

class GamelistTest {
    private val drive = parseGamelist("""<?xml version="1.0"?>
<alternativeEmulator>
	<label>Snes9x - Current</label>
</alternativeEmulator>
<gameList>
	<!-- <game><path>./hidden.zip</path></game> -->
	<game>
		<path>./Sub/Tom &amp; Jerry.zip</path>
		<name>Tom &amp; Jerry</name>
		<desc>Text with <![CDATA[<odd>]]> bits.</desc>
		<rating>0.85</rating>
		<favorite>true</favorite>
		<playcount>3</playcount>
		<playtime>589</playtime>
		<altemulator>bsnes (Standalone)</altemulator>
	</game>
	<game><path>./b.zip</path><name>Game B</name><desc>About B</desc><genre>Platform</genre><playcount>9</playcount><favorite>true</favorite></game>
	<folder><path>./Sub</path><name>Sub</name></folder>
	<game><path>./other.zip</path><name>Other</name></game>
	<game />
</gameList>""")

    @Test fun readsTitlesPastTheSecondRootAndComments() {
        assertEquals(setOf("sub/tom & jerry.zip", "b.zip", "sub", "other.zip"), drive.games.keys)
        assertEquals(Meta("Tom & Jerry", 0.85f, true, 589), drive.meta("sub/tom & jerry.zip"))
        assertEquals("<odd> & \u00e9", decodeXml("<![CDATA[<odd>]]> &amp; &#xe9;"))
        assertEquals("a & b &nope; &", decodeXml("a & b &nope; &"))
    }

    @Test fun addsOnlyWantedGamesWithoutTheirWindowsEmulator() {
        for (device in listOf(null, "", "<?xml version=\"1.0\"?>\n<gameList />\n")) {
            val merged = mergeGamelist(device, drive, setOf("sub/tom & jerry.zip", "missing.zip"))
            assertEquals(1, merged.added)
            val now = parseGamelist(merged.text)
            assertEquals(setOf("sub/tom & jerry.zip"), now.games.keys)
            assertFalse(merged.text.contains("altemulator") || merged.text.contains("bsnes"))
            assertTrue(merged.text.contains("<desc>Text with <![CDATA[<odd>]]> bits.</desc>"))
            assertEquals(589L, now.meta("sub/tom & jerry.zip")!!.playSeconds)
        }
    }

    @Test fun keepsWhatTheDeviceAlreadyKnows() {
        val device = """<?xml version="1.0"?>
<alternativeEmulator>
	<label>PPSSPP (Standalone)</label>
</alternativeEmulator>
<gameList>
	<game>
		<path>./b.zip</path>
		<name>b</name>
		<genre>My genre</genre>
		<playcount>1</playcount>
	</game>
	<game>
		<path>./mine.zip</path>
		<name>Mine</name>
	</game>
</gameList>
"""
        val merged = mergeGamelist(device, drive, setOf("b.zip"))
        assertEquals(0 to 1, merged.added to merged.completed)
        val b = parseGamelist(merged.text).games.getValue("b.zip").fields.mapValues { it.value.raw }
        assertEquals(mapOf("path" to "./b.zip", "name" to "Game B", "genre" to "My genre", "playcount" to "1", "desc" to "About B"), b)
        assertTrue(merged.text.contains("<label>PPSSPP (Standalone)</label>") && merged.text.contains("<name>Mine</name>"))
        // a second import changes nothing
        assertEquals(Merged(merged.text, 0, 0), mergeGamelist(merged.text, drive, setOf("b.zip")))
        // a title chosen on the device stays
        val renamed = device.replace("<name>b</name>", "<name>My title</name>")
        assertTrue(mergeGamelist(renamed, drive, setOf("b.zip")).text.contains("<name>My title</name>"))
    }

    @Test fun refusesDamagedGamelists() {
        for (bad in listOf("nothing", "<gameList>", "<gameList><game><path>a</path>", "<gameList><game></folder></gameList>", "<gameList><game")) {
            assertThrows(bad, IllegalArgumentException::class.java) { mergeGamelist(bad, drive, setOf("b.zip")) }
        }
    }

    @Test fun findsArtworkOfPickedGamesOnly() {
        val tree = mapOf(
            "" to listOf(Entry("EMU", true), Entry("ES-DE", true)),
            "ES-DE" to listOf(Entry("gamelists", true), Entry("media", true)),
            "ES-DE/gamelists" to listOf(Entry("snes", true)),
            "ES-DE/gamelists/snes" to listOf(Entry("gamelist.xml", false, 900)),
            "ES-DE/media" to listOf(Entry("snes", true)),
            "ES-DE/media/snes" to listOf(Entry("covers", true), Entry("videos", true), Entry("manuals", true), Entry("readme.txt", false, 1)),
            "ES-DE/media/snes/covers" to listOf(Entry("B.png", false, 10), Entry("other.png", false, 99), Entry("Sub", true)),
            "ES-DE/media/snes/covers/Sub" to listOf(Entry("Tom & Jerry.jpg", false, 20), Entry("b.png", false, 77)),
            "ES-DE/media/snes/manuals" to listOf(Entry("b.pdf", false, 5000), Entry("Sub", true)),
            "ES-DE/media/snes/manuals/Sub" to listOf(Entry("Tom & Jerry.PDF", false, 6000)),
            "ES-DE/media/snes/videos" to listOf(Entry("b.mp4", false, 300)))
        val index = DriveIndex { path -> tree.getValue(path) }
        val snes = Console("snes", "SNES", "EMU/snes", "ES-DE/gamelists/snes", "ES-DE/media/snes")
        val gba = Console("gba", "GBA", "EMU/gba", "ES-DE/gamelists/gba", "ES-DE/media/gba")
        val picks = listOf(Pick("EMU/snes/b.zip", "snes/b.zip", 1), Pick("EMU/snes/Sub/Tom & Jerry.zip", "snes/Sub/Tom & Jerry.zip", 1),
            Pick("EMU/gba/x.zip", "gba/x.zip", 1), Pick("elsewhere/y.zip", "elsewhere/y.zip", 1))
        val plan = planInfo(picks, listOf(snes, gba), index, { drive }) { if (it == "snes/videos") setOf("b.mp4") else emptySet() }
        assertEquals(listOf("snes/covers/B.png" to 10L, "snes/covers/Sub/Tom & Jerry.jpg" to 20L),
            plan.artwork.map { it.relative to it.bytes })
        assertEquals(2 to 30L, plan.described to plan.bytes)
        assertNull(plan.systems.single { it.name == "gba" }.gamelist)
    }

    @Test fun noticesAMovedMediaFolder() {
        val line = { v: String -> "<?xml version=\"1.0\"?>\n<bool name=\"X\" value=\"true\" />\n<string name=\"MediaDirectory\" value=\"$v\" />" }
        assertNull(customMedia(line("")))
        assertNull(customMedia(line("/storage/emulated/0/ES-DE/downloaded_media/")))
        assertEquals("/storage/025A-6BF2/media", customMedia(line("/storage/025A-6BF2/media")))
        assertNull(customMedia("<string name=\"ROMDirectory\" value=\"/x\" />"))
    }
}
