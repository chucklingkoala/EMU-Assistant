package com.chucklingkoala.emuassistant

import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/** How much of a console is on the device. [art]: artwork files still missing, null when nobody looked. */
internal data class Tally(val copied: Int, val total: Int, val art: Int?)

/**
 * What was copied before, for one ROM folder. It is kept in the app's own storage, never on the drive.
 * Every finished file adds a line, so a copy that is cut off loses nothing. The last line about
 * something counts.
 */
internal class Copied(private val file: File) {
    private val files = mutableMapOf<String, Long>()
    private val known = mutableMapOf<String, Tally>()
    val tallies: Map<String, Tally> get() = known.toMap()

    init {
        if (file.isFile) file.forEachLine { line ->
            val p = line.split('\t')
            when {
                p[0] == "file" && p.size == 3 -> p[1].toLongOrNull()?.let { files[p[2]] = it }
                p[0] == "console" && p.size == 5 -> {
                    val copied = p[1].toIntOrNull()
                    val total = p[2].toIntOrNull()
                    if (copied != null && total != null) known[p[4]] = Tally(copied, total, p[3].toIntOrNull())
                }
                p[0] == "gone" && p.size == 2 -> known.remove(p[1])
            }
        }
    }

    private fun write(line: String) = file.appendText(line + "\n")

    /** [relative]: the place below the ROM folder. */
    fun add(relative: String, bytes: Long) {
        val key = relative.lowercase()
        if (files.put(key, bytes) != bytes) write("file\t$bytes\t$key")
    }

    fun tally(place: String, now: Tally) {
        val key = place.lowercase()
        if (known.put(key, now) != now) write("console\t${now.copied}\t${now.total}\t${now.art ?: "-"}\t$key")
    }

    /** The device has no game of this console any more. What was copied once stays known. */
    fun forget(place: String) {
        if (known.remove(place.lowercase()) != null) write("gone\t${place.lowercase()}")
    }

    fun has(place: String, game: Game): Boolean = game.entries.all { e ->
        val key = "$place/${e.name}".lowercase()
        if (e.directory) files.keys.any { it.startsWith("$key/") } else key in files
    }
}

/** The ticked games that are not copied yet, so that closing the app or the drive doesn't lose them. */
internal class Ticks(private val file: File) {
    fun load(): Map<String, Set<String>> = if (!file.isFile) emptyMap() else file.readLines()
        .map { it.split('\t') }.filter { it.size == 2 }.groupBy({ it[0] }, { it[1] }).mapValues { it.value.toSet() }

    fun save(ticks: Map<String, Set<String>>) {
        val fresh = File(file.path + ".new")
        fresh.writeText(ticks.entries.joinToString("") { (console, games) -> games.joinToString("") { "$console\t$it\n" } })
        Files.move(fresh.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
    }
}
