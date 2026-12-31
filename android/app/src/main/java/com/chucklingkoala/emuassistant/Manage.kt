package com.chucklingkoala.emuassistant

// The ticks say which games the device should have. What is ticked and not here gets copied, what is
// here and not ticked any more gets removed. The rules for removing are those of the Windows app's
// src/dropped.rs: only files that are the same as on the drive go, and saves always stay.

/** Files by game by console folder. */
internal typealias Library = Map<String, Map<String, List<DriveFile>>>

private val saveKinds = setOf("srm", "sav", "mcd", "mcr", "ps2", "gci", "dsv", "sra", "eep", "fla", "mpk", "rtc", "vmu")
private val saveFolders = setOf("saves", "save", "savedata", "savefiles", "states", "state", "savestates", "sstates", "statesaves", "memcards", "memcard")

/** A save next to a game. [path] is below the console's folder. */
internal fun isSave(path: String): Boolean {
    val parts = path.lowercase().split('/')
    val kind = parts.last().substringAfterLast('.', "")
    return kind in saveKinds || kind.startsWith("state") || ".state" in parts.last() || parts.last().startsWith("vmu_save") ||
        parts.dropLast(1).any { it in saveFolders }
}

/** The files of a game itself. [root]: its console's folder on the drive. */
internal fun ownFiles(files: List<DriveFile>, root: String) = files.filter { !isSave(it.path.drop(root.length + 1)) }

/** Whether the device has all [files] of a game. [mine]: its sizes by lowercase path in the console's folder. */
internal fun isHere(files: List<DriveFile>, root: String, mine: Map<String, Long>): Boolean {
    val own = ownFiles(files, root)
    return own.isNotEmpty() && own.all { mine[it.path.drop(root.length + 1).lowercase()] == it.bytes }
}

/** The games in [from] that [other] doesn't have. */
internal fun without(from: Library, other: Library): Library =
    from.mapValues { (console, games) -> games - other[console].orEmpty().keys }.filterValues { it.isNotEmpty() }

/** The ticks after looking at the device again: [found] is here now, [before] was here the last time. */
internal fun ticksFor(ticks: Library, before: Library, found: Library): Library =
    (without(ticks, before).keys + found.keys).associateWith { ticks[it].orEmpty() - before[it].orEmpty().keys + found[it].orEmpty() }

/** What to remove. The files are below the ROM folder, [art] is below the media folder. */
internal data class Removal(val games: Int, val files: List<Pick>, val art: List<Artwork>) {
    val bytes = files.sumOf { it.bytes }
    val artBytes = art.sumOf { it.bytes }
}

/** The artwork no other game uses. [others]: files that stay or are to come, below the console's folder. */
internal fun looseArt(art: List<Artwork>, others: Collection<String>): List<Artwork> {
    val names = others.filter { !isSave(it) }.flatMap { path -> path.lowercase().split('/').flatMap { listOf(it, stem(it)) } }.toSet()
    return art.filter { stem(it.relative.substringAfterLast('/')) !in names }
}
