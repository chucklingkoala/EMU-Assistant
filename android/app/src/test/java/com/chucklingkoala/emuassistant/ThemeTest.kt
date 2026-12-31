package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Console
import com.chucklingkoala.emuassistant.usb.Entry
import org.junit.Assert.*
import org.junit.Test

class ThemeTest {
    private val consoles = listOf(Console("psx", "PS1", "EMU/psx"), Console("nes", "NES", "EMU/nes", "ES-DE/ES-DE/gamelists/nes"))
    private fun settings(name: String) = """<bool name="ThemeVariantTriggers" value="true" />
        <string name="Theme" value="$name" /><string name="ThemeVariant" value="carousel" />"""

    /** A drive with these files, by path. */
    private fun find(files: Map<String, String>, list: List<Console> = consoles): PcTheme? {
        val drive = DriveIndex { folder ->
            files.keys.filter { folder.isEmpty() || it.startsWith("$folder/") }.map { if (folder.isEmpty()) it else it.drop(folder.length + 1) }
                .map { Entry(it.substringBefore('/'), '/' in it) }.distinct()
        }
        return pcTheme(list, drive) { files.getValue(it) }
    }

    @Test fun findsTheThemeThePcUses() {
        val home = "ES-DE/ES-DE"
        val files = mapOf("$home/settings/es_settings.xml" to settings("cathode-es-de"),
            "$home/themes/cathode-es-de/capabilities.xml" to "<themeCapabilities><themeName>Cathode &amp; Co</themeName>",
            "$home/themes/other/capabilities.xml" to "")
        assertEquals(PcTheme("cathode-es-de", "Cathode & Co", "$home/themes/cathode-es-de"), find(files))
        // the drive has ES-DE's settings, but its themes were not copied
        assertEquals(PcTheme("cathode-es-de", "cathode-es-de", null), find(files.filterKeys { "/themes/" !in it }))
        assertNull(find(files.filterKeys { "/settings/" !in it }))
        assertNull(find(files, consoles.take(1)))
    }

    @Test fun findsThemesThatCameWithEsDe() {
        val files = mapOf("ES-DE/ES-DE/settings/es_settings.xml" to settings("slate-es-de"), "ES-DE/themes/slate-es-de/theme.xml" to "")
        assertEquals(PcTheme("slate-es-de", "slate-es-de", "ES-DE/themes/slate-es-de"), find(files))
        // also when ES-DE's folder is the drive itself
        val top = mapOf("settings/es_settings.xml" to settings("t"), "themes/t/theme.xml" to "")
        assertEquals("themes/t", find(top, listOf(Console("nes", "NES", "EMU/nes", "gamelists/nes")))?.source)
    }

    @Test fun ignoresTheBundledThemeAndUnsafeNames() {
        for (name in listOf("linear-es-de", "", "../settings", "a/b", ".git"))
            assertNull(name, find(mapOf("ES-DE/ES-DE/settings/es_settings.xml" to settings(name))))
    }

    @Test fun copiesWhatIsMissingAndNeverMixesVersions() {
        val theme = PcTheme("t", "T", "x/themes/t")
        val files = listOf(DriveFile("x/themes/t/theme.xml", 10), DriveFile("x/themes/t/_inc/A.webp", 20))
        val fresh = planTheme(theme, files, emptyMap())
        assertEquals(listOf("themes/t/theme.xml", "themes/t/_inc/A.webp"), fresh.todo.map { it.relative })
        assertEquals(30L, fresh.bytes)
        // a copy that was stopped goes on
        assertEquals(listOf("x/themes/t/_inc/A.webp"), planTheme(theme, files, mapOf("theme.xml" to 10L)).todo.map { it.source })
        assertTrue(planTheme(theme, files, mapOf("theme.xml" to 10L, "_inc/a.webp" to 20L, "own.xml" to 1L)).here)
        val other = planTheme(theme, files, mapOf("theme.xml" to 11L))
        assertTrue(other.other && other.todo.isEmpty() && !other.here)
        assertFalse(planTheme(theme.copy(source = null), emptyList(), emptyMap()).here)
    }
}
