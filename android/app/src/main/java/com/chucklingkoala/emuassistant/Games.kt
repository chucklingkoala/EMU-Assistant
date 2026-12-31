package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Entry
import java.util.Locale

/** One file to copy, by its path on the drive. */
internal data class DriveFile(val path: String, val bytes: Long)

/** One game of a console: all the files and folders directly in the console's folder that belong to it. */
internal class Game(val key: String, val entries: List<Entry>, val meta: Meta?) {
    val title get() = meta?.title ?: key
    /** Unknown for games in a folder of their own until they are picked. */
    val bytes: Long? = if (entries.any { it.directory }) null else entries.sumOf { it.size }
}

private val sheets = setOf("cue", "gdi", "m3u")
private val helpers = setOf("systeminfo.txt", "metadata.txt", "noload.txt")

private fun ext(name: String) = name.substringAfterLast('.', "").lowercase()
internal fun stem(name: String) = name.substringBeforeLast('.').lowercase()

/** Names that can be created on Android, without ES-DE's helper files. */
internal fun usable(name: String) = name.isNotBlank() && !name.startsWith('.') && name.lowercase() !in helpers &&
    name.none { it.isISOControl() || it in "\\:" }

/** The files a cue sheet, gdi file or playlist names, as written in it. */
internal fun references(name: String, text: String): List<String> {
    fun quoted(line: String) = line.split('"').takeIf { it.size >= 3 }?.get(1)
    fun word(line: String, at: Int) = line.split(Regex("\\s+")).getOrNull(at)
    return text.removePrefix("\uFEFF").lines().map { it.trim() }.mapNotNull { line ->
        when (ext(name)) {
            "cue" -> if (line.startsWith("FILE ", true)) quoted(line) ?: word(line, 1) else null
            "gdi" -> quoted(line) ?: word(line, 4)
            else -> line.takeIf { it.isNotEmpty() && !it.startsWith('#') }
        }
    }
}

/**
 * Groups what is in a console's folder into games, like the Windows app: files with the same name
 * belong together, and a sheet or playlist brings the files it names. [read] gives a sheet's text.
 */
internal fun groupGames(entries: List<Entry>, known: Gamelist?, read: (String) -> String?): List<Game> {
    class Group(var key: String, val entries: MutableList<Entry>)
    val units = mutableListOf<Group>()
    val byStem = mutableMapOf<String, Group>()
    val owner = mutableMapOf<String, Group>()
    for (e in entries.filter { usable(it.name) }.sortedBy { it.name.lowercase() }) {
        val there = if (e.directory) null else byStem[stem(e.name)]
        val unit = there ?: Group(e.name, mutableListOf()).also {
            units += it
            if (!e.directory) byStem[stem(e.name)] = it
        }
        unit.entries += e
        // a playlist or cue sheet names the whole game
        if (there != null && !e.directory && ext(e.name) in sheets && ext(unit.key) !in sheets) unit.key = e.name
        owner[e.name.lowercase()] = unit
    }
    for (unit in units.toList()) for (sheet in unit.entries.toList()) {
        if (sheet.directory || ext(sheet.name) !in sheets) continue
        for (ref in references(sheet.name, read(sheet.name).orEmpty())) {
            val first = ref.replace('\\', '/').removePrefix("./").substringBefore('/').lowercase()
            val other = owner[first] ?: continue
            if (other === unit || other.entries.isEmpty() || unit.entries.isEmpty()) continue
            unit.entries += other.entries
            other.entries.forEach { owner[it.name.lowercase()] = unit }
            other.entries.clear()
        }
    }
    // a folder without an entry of its own takes the title of the only game in it
    val inside = known?.games?.keys.orEmpty().filter { '/' in it }.groupBy { it.substringBefore('/') }
    return units.filter { it.entries.isNotEmpty() }.map { unit ->
        val key = gameKey(unit.key)
        val meta = known?.meta(key) ?: unit.entries.firstNotNullOfOrNull { known?.meta(gameKey(it.name)) }
            ?: inside[key]?.singleOrNull()?.let { known?.meta(it) }
        Game(unit.key, unit.entries, meta)
    }
}

internal enum class Sort(val text: String) { NAME("Name"), RATING("Rating"), TIME("Play time"), SIZE("Size"), FAVORITE("Favourites") }
internal enum class Show(val text: String) { ALL("All games"), FAVORITES("Favourites"), PLAYED("Played before"), NEVER("Never played"), NEW("Not copied yet"), HERE("On this device") }

private inline fun <reified T : Enum<T>> T.next() = enumValues<T>().let { it[(ordinal + 1) % it.size] }

/** How the games are listed. The choices go round with one button. */
internal data class GamesView(val sort: Sort = Sort.NAME, val show: Show = Show.ALL, val rating: Int = 0) {
    fun nextSort() = copy(sort = sort.next())
    fun nextShow() = copy(show = show.next())
    fun nextRating() = copy(rating = when (rating) { 0 -> 60; 90 -> 0; else -> rating + 10 })

    /** [copied]: the keys of the games that were copied before. [here]: of those on the device now. */
    fun rows(games: List<Game>, copied: Set<String> = emptySet(), here: Set<String> = emptySet()): List<Game> {
        val shown = games.filter { g ->
            when (show) {
                Show.ALL -> true
                Show.FAVORITES -> g.meta?.favorite == true
                Show.PLAYED -> (g.meta?.playSeconds ?: 0) > 0
                Show.NEVER -> (g.meta?.playSeconds ?: 0) == 0L
                Show.NEW -> g.key !in copied
                Show.HERE -> g.key in here
            } && (g.meta?.rating ?: 0f) * 100 + 0.5f >= rating
        }
        // numbers start with the highest; equal ones by name
        val number: (Game) -> Double = { g ->
            when (sort) {
                Sort.NAME -> 0.0
                Sort.RATING -> (g.meta?.rating ?: -1f).toDouble()
                Sort.TIME -> (g.meta?.playSeconds ?: 0).toDouble()
                Sort.SIZE -> (g.bytes ?: -1).toDouble()
                Sort.FAVORITE -> if (g.meta?.favorite == true) 1.0 else 0.0
            }
        }
        return shown.sortedWith(compareByDescending(number).thenBy { it.title.lowercase() })
    }
}

internal fun playTime(seconds: Long) = when {
    seconds <= 0 -> ""
    seconds < 3600 -> "${maxOf(seconds / 60, 1)} min"
    else -> "%.1f h".format(Locale.ROOT, seconds / 3600.0)
}

internal fun duration(seconds: Long) = when {
    seconds >= 3600 -> "%dh %02dm".format(Locale.ROOT, seconds / 3600, seconds % 3600 / 60)
    seconds >= 60 -> "%dm %02ds".format(Locale.ROOT, seconds / 60, seconds % 60)
    else -> "${seconds}s"
}

internal fun count(n: Int, one: String, many: String = one + "s") = if (n == 1) "1 $one" else "$n $many"

/** The row to jump to from [row] in a list by name: the next or previous other first letter. */
internal fun nextLetter(titles: List<String>, row: Int, forward: Boolean): Int {
    if (titles.isEmpty()) return 0
    fun first(r: Int) = titles[r].firstOrNull()?.lowercaseChar()?.let { if (it.isLetter()) it else '0' }
    if (forward) return (row + 1 until titles.size).firstOrNull { first(it) != first(row) } ?: titles.lastIndex
    fun start(of: Int): Int {
        var r = of
        while (r > 0 && first(r - 1) == first(of)) r--
        return r
    }
    // to the start of this letter first, then of the one before it
    val s = start(row)
    return if (s < row || s == 0) s else start(s - 1)
}
