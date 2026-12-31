package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Console
import com.chucklingkoala.emuassistant.usb.Entry

/** One artwork file. [relative] is below ES-DE's media folder. */
internal data class Artwork(val source: String, val relative: String, val bytes: Long)

internal data class SystemInfo(val name: String, val gamelist: String?, val wanted: Set<String>,
                               val described: Int, val artwork: List<Artwork>)

internal data class InfoPlan(val systems: List<SystemInfo>) {
    val described = systems.sumOf { it.described }
    val artwork = systems.flatMap { it.artwork }
    val bytes = artwork.sumOf { it.bytes }
}

/** Finds folders without asking the reader for paths that may not exist. */
internal class DriveIndex(private val list: (String) -> List<Entry>) {
    private val seen = mutableMapOf<String, List<Entry>>()

    fun entries(path: String): List<Entry>? {
        seen[path.lowercase()]?.let { return it }
        if (path.isNotEmpty() && find(path)?.directory != true) return null
        return list(path).also { seen[path.lowercase()] = it }
    }

    fun find(path: String): Entry? {
        val name = path.substringAfterLast('/')
        return entries(path.substringBeforeLast('/', ""))?.firstOrNull { it.name.equals(name, true) }
    }
}

internal fun List<Console>.of(path: String) = filter { path.startsWith(it.path + "/", true) }.maxByOrNull { it.path.length }

/** Scraped manuals are large and not needed to play. */
private fun skipped(name: String) = name.endsWith(".pdf", true)

/**
 * What the drive knows about [picks]: gamelist entries, and the artwork the device lacks.
 * [there] lists the lowercase names already in a folder below the device's media folder.
 */
internal fun planInfo(picks: List<Pick>, consoles: List<Console>, drive: DriveIndex,
                      gamelist: (String) -> Gamelist?, there: (String) -> Set<String>): InfoPlan {
    val bySystem = picks.mapNotNull { pick ->
        val console = consoles.of(pick.source) ?: return@mapNotNull null
        val rest = pick.source.drop(console.path.length + 1)
        // ES-DE finds a game's details by its place below the system's folder
        (console to rest).takeIf { pick.relative.equals("${console.name}/$rest", true) }
    }.groupBy({ it.first }, { it.second })
    return InfoPlan(bySystem.map { (console, games) ->
        // a folder can be a game itself, such as "Game.m3u" with the discs in it
        val above = games.flatMap { game -> game.indices.filter { game[it] == '/' }.map { game.substring(0, it) } }.distinct()
        val wanted = (games + above).map(::gameKey).toSet()
        val file = console.gamelist?.let { "$it/gamelist.xml" }?.takeIf { drive.find(it)?.directory == false }
        val known = file?.let(gamelist)
        val art = mutableListOf<Artwork>()
        console.media?.let { media ->
            fun parent(path: String) = path.substringBeforeLast('/', "")
            fun name(path: String) = path.substringAfterLast('/')
            val folders = (games.map { parent(it) to stem(name(it)) } +
                above.flatMap { listOf(parent(it) to stem(name(it)), parent(it) to name(it).lowercase()) })
                .groupBy({ it.first }, { it.second })
            drive.entries(media).orEmpty().filter { it.directory }.forEach { kind ->
                folders.forEach { (sub, stems) ->
                    val tail = if (sub.isEmpty()) kind.name else "${kind.name}/$sub"
                    val names = stems.toSet()
                    val found = drive.entries("$media/$tail").orEmpty()
                        .filter { !it.directory && !it.name.startsWith('.') && !skipped(it.name) && stem(it.name) in names }
                    val have = if (found.isEmpty()) emptySet() else there("${console.name}/$tail")
                    found.filter { it.name.lowercase() !in have }
                        .mapTo(art) { Artwork("$media/$tail/${it.name}", "${console.name}/$tail/${it.name}", it.size) }
                }
            }
        }
        SystemInfo(console.name, file, wanted, known?.games?.count { (key, node) -> key in wanted && !node.folder } ?: 0, art)
    })
}

/** ES-DE's MediaDirectory when it was moved away from its usual place. */
internal fun customMedia(settings: String): String? =
    Regex("<string\\s+name=\"MediaDirectory\"\\s+value=\"([^\"]*)\"").find(settings)?.groupValues?.get(1)
        ?.let(::decodeXml)?.trim()?.trimEnd('/')?.takeIf { it.isNotEmpty() && !it.endsWith("/ES-DE/downloaded_media", true) }
