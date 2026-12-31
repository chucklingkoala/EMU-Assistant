package com.chucklingkoala.emuassistant

import com.chucklingkoala.emuassistant.usb.Console

/** The theme ES-DE uses on the PC. [folder] is its name and [source] its place on the drive, null when it isn't there. */
internal data class PcTheme(val folder: String, val title: String, val source: String?)

/** ES-DE for Android comes with this one. */
private const val BUNDLED = "linear-es-de"

/** Which theme the PC uses, from ES-DE's settings on the drive. Null when unknown, or when every device has it. */
internal fun pcTheme(consoles: List<Console>, drive: DriveIndex, read: (String) -> String?): PcTheme? {
    // gamelists, settings and themes are next to each other in ES-DE's own folder
    val home = consoles.mapNotNull { it.gamelist }.firstNotNullOfOrNull { path ->
        "/$path/".lowercase().lastIndexOf("/gamelists/").takeIf { it >= 0 }?.let { path.take(maxOf(it - 1, 0)) }
    } ?: return null
    fun inside(folder: String, name: String) = if (folder.isEmpty()) name else "$folder/$name"
    val settings = inside(home, "settings/es_settings.xml").takeIf { drive.find(it)?.directory == false }?.let(read) ?: return null
    val folder = Regex("<string\\s+name=\"Theme\"\\s+value=\"([^\"]*)\"").find(settings)?.groupValues?.get(1)?.let(::decodeXml)
        ?.takeIf { usable(it) && '/' !in it && !it.equals(BUNDLED, true) } ?: return null
    // a portable ES-DE keeps the themes it came with one level up
    val source = listOf(home, home.substringBeforeLast('/', "")).distinct().map { inside(it, "themes/$folder") }
        .firstOrNull { drive.find(it)?.directory == true }
    val title = source?.let { "$it/capabilities.xml" }?.takeIf { drive.find(it)?.directory == false }?.let(read)
        ?.let { Regex("<themeName>([^<]+)</themeName>").find(it)?.groupValues?.get(1)?.let(::decodeXml)?.trim() }
    return PcTheme(folder, title?.ifEmpty { null } ?: folder, source)
}

/** [todo]: the files the device lacks, below ES-DE's folder. [other]: the device has another version, which stays. */
internal data class ThemePlan(val theme: PcTheme, val todo: List<Artwork> = emptyList(), val other: Boolean = false) {
    val bytes = todo.sumOf { it.bytes }
    val missing get() = theme.source == null
    val here get() = !missing && !other && todo.isEmpty()
}

/** [files]: the theme on the drive. [mine]: sizes on the device, by lowercase path in the theme's folder. */
internal fun planTheme(theme: PcTheme, files: List<DriveFile>, mine: Map<String, Long>): ThemePlan {
    val source = theme.source ?: return ThemePlan(theme)
    val all = files.map { it to it.path.drop(source.length + 1) }
    // old and new files of a theme don't work together, so it is never mixed
    if (all.any { (file, name) -> mine[name.lowercase()].let { it != null && it != file.bytes } }) return ThemePlan(theme, other = true)
    return ThemePlan(theme, all.filter { (_, name) -> name.lowercase() !in mine }
        .map { (file, name) -> Artwork(file.path, "themes/${theme.folder}/$name", file.bytes) })
}
