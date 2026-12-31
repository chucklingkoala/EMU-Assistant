package com.chucklingkoala.emuassistant

// ES-DE writes <alternativeEmulator> next to <gameList>, so a gamelist can have two root elements
// and a normal XML parser rejects it. This reads just enough structure to find the games, and
// merges by inserting text, so everything it does not understand stays as it was.

private class Tag(val name: String, val start: Int, val end: Int, val opens: Boolean, val closes: Boolean)

internal class Field(val raw: String, val start: Int, val end: Int)

internal class GameNode(val folder: Boolean, val closeAt: Int, val fields: Map<String, Field>) {
    val key get() = fields["path"]?.let { gameKey(decodeXml(it.raw)) }.orEmpty()
}

internal data class Meta(val title: String?, val rating: Float?, val favorite: Boolean, val playSeconds: Long)

internal class Gamelist(val nodes: List<GameNode>, val closeAt: Int, val selfClosed: IntRange?) {
    /** Games by path. A game wins from a folder with the same path. */
    val games: Map<String, GameNode> = nodes.filter { it.key.isNotEmpty() }.sortedBy { !it.folder }.associateBy { it.key }

    fun meta(key: String): Meta? = games[key]?.fields?.let { f ->
        fun text(tag: String) = f[tag]?.let { decodeXml(it.raw).trim() }?.takeIf { it.isNotEmpty() }
        Meta(text("name"), text("rating")?.toFloatOrNull()?.takeIf { it > 0 }?.coerceAtMost(1f),
            text("favorite") == "true", text("playtime")?.toLongOrNull() ?: 0)
    }
}

/** The form paths below a system's ROM folder are compared in: `./Sub/A.zip` -> `sub/a.zip`. */
internal fun gameKey(path: String) = path.trim().replace('\\', '/').removePrefix("./").trim('/').lowercase()

internal fun decodeXml(raw: String): String {
    val out = StringBuilder()
    var at = 0
    while (at < raw.length) {
        if (raw.startsWith("<![CDATA[", at)) {
            val end = raw.indexOf("]]>", at).let { if (it < 0) raw.length else it }
            out.append(raw, at + 9, maxOf(end, at + 9))
            at = minOf(end + 3, raw.length)
            continue
        }
        val end = if (raw[at] == '&') raw.indexOf(';', at) else -1
        val value = if (end in (at + 2)..(at + 10)) when (val name = raw.substring(at + 1, end)) {
            "amp" -> "&"
            "lt" -> "<"
            "gt" -> ">"
            "quot" -> "\""
            "apos" -> "'"
            else -> {
                val code = if (name.startsWith("#x")) name.drop(2).toIntOrNull(16) else name.removePrefix("#").toIntOrNull()
                code?.takeIf { name[0] == '#' && Character.isValidCodePoint(it) }?.let { String(Character.toChars(it)) }
            }
        } else null
        if (value != null) {
            out.append(value)
            at = end + 1
        } else out.append(raw[at++])
    }
    return out.toString()
}

private fun nextTag(xml: String, from: Int): Tag? {
    var at = from
    while (true) {
        at = xml.indexOf('<', at)
        if (at < 0) return null
        val skip = when {
            xml.startsWith("<!--", at) -> "-->"
            xml.startsWith("<![CDATA[", at) -> "]]>"
            xml.startsWith("<?", at) -> "?>"
            xml.startsWith("<!", at) -> ">"
            else -> null
        }
        if (skip != null) {
            val end = xml.indexOf(skip, at + 2)
            require(end >= 0) { "Damaged gamelist." }
            at = end + skip.length
            continue
        }
        var end = at + 1
        var quote = 0.toChar()
        while (end < xml.length && (quote != 0.toChar() || xml[end] != '>')) {
            val c = xml[end++]
            if (quote != 0.toChar()) { if (c == quote) quote = 0.toChar() } else if (c == '"' || c == '\'') quote = c
        }
        require(end < xml.length) { "Damaged gamelist." }
        val closing = xml[at + 1] == '/'
        val body = xml.substring(at + if (closing) 2 else 1, end)
        val name = body.trimEnd('/').takeWhile { !it.isWhitespace() }
        require(name.isNotEmpty()) { "Damaged gamelist." }
        return Tag(name, at, end + 1, !closing, closing || body.endsWith('/'))
    }
}

/** The tag that closes [open], past any elements inside it. */
private fun closeOf(xml: String, open: Tag): Tag {
    var depth = 1
    var at = open.end
    while (true) {
        val tag = requireNotNull(nextTag(xml, at)) { "Damaged gamelist." }
        if (tag.opens && !tag.closes) depth++ else if (!tag.opens) depth--
        if (depth == 0) {
            require(tag.name == open.name) { "Damaged gamelist." }
            return tag
        }
        at = tag.end
    }
}

internal fun parseGamelist(xml: String): Gamelist {
    var tag = nextTag(xml, 0)
    while (tag != null && tag.name != "gameList") tag = nextTag(xml, if (tag.closes) tag.end else closeOf(xml, tag).end)
    val list = requireNotNull(tag) { "Damaged gamelist." }
    if (list.closes) return Gamelist(emptyList(), list.start, list.start until list.end)
    val nodes = mutableListOf<GameNode>()
    var at = list.end
    while (true) {
        val item = requireNotNull(nextTag(xml, at)) { "Damaged gamelist." }
        if (!item.opens) {
            require(item.name == "gameList") { "Damaged gamelist." }
            return Gamelist(nodes, item.start, null)
        }
        if (item.closes) { at = item.end; continue }
        val close = closeOf(xml, item)
        if (item.name == "game" || item.name == "folder") {
            val fields = linkedMapOf<String, Field>()
            var inner = nextTag(xml, item.end)
            while (inner != null && inner.start < close.start) {
                if (inner.closes) { inner = nextTag(xml, inner.end); continue }
                val end = closeOf(xml, inner)
                fields.putIfAbsent(inner.name, Field(xml.substring(inner.end, end.start), inner.end, end.start))
                inner = nextTag(xml, end.end)
            }
            nodes += GameNode(item.name == "folder", close.start, fields)
        }
        at = close.end
    }
}

internal data class Merged(val text: String, val added: Int, val completed: Int)

// What a scraper knows. Favourites and play counts of a game the device already lists stay its own.
private val described = listOf("name", "sortname", "desc", "rating", "releasedate", "developer", "publisher", "genre", "players")

/**
 * Adds what [drive] says about the games in [wanted] to [device], the device's own gamelist.
 * New games are added whole, without the choice of a Windows emulator. Games the device already
 * lists only get the descriptions they lack.
 */
internal fun mergeGamelist(device: String?, drive: Gamelist, wanted: Set<String>): Merged {
    val base = device?.takeIf { it.isNotBlank() } ?: "<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n"
    val mine = parseGamelist(base)
    val edits = mutableListOf<Triple<Int, Int, String>>()
    val fresh = StringBuilder()
    var added = 0
    var completed = 0
    for (key in wanted) {
        val theirs = drive.games[key] ?: continue
        val own = mine.games[key]
        if (own == null) {
            val tag = if (theirs.folder) "folder" else "game"
            fresh.append("\t<$tag>\n")
            theirs.fields.filterKeys { it != "altemulator" }.forEach { (name, f) -> fresh.append("\t\t<$name>${f.raw}</$name>\n") }
            fresh.append("\t</$tag>\n")
            added++
            continue
        }
        var changed = false
        for (name in described) {
            val value = theirs.fields[name]?.raw?.takeIf { it.isNotBlank() } ?: continue
            val old = own.fields[name]
            // ES-DE fills in the file name for a game that was never scraped
            val placeholder = old != null && (old.raw.isBlank() || name == "name" &&
                decodeXml(old.raw).trim().equals(key.substringAfterLast('/').substringBeforeLast('.'), true))
            if (old == null) edits += Triple(own.closeAt, own.closeAt, "\t<$name>$value</$name>\n\t")
            else if (placeholder && old.raw != value) edits += Triple(old.start, old.end, value)
            else continue
            changed = true
        }
        if (changed) completed++
    }
    if (added > 0) {
        val self = mine.selfClosed
        if (self != null) edits += Triple(self.first, self.last + 1, "<gameList>\n$fresh</gameList>")
        else edits += Triple(mine.closeAt, mine.closeAt, (if (base[mine.closeAt - 1] == '\n') "" else "\n") + fresh)
    }
    val text = StringBuilder(base)
    // from the end, so earlier positions stay valid; inserts at one place keep their order
    edits.withIndex().sortedWith(compareByDescending<IndexedValue<Triple<Int, Int, String>>> { it.value.first }.thenByDescending { it.index })
        .forEach { (_, e) -> text.replace(e.first, e.second, e.third) }
    return Merged(text.toString(), added, completed)
}
