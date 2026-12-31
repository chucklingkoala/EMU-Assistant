package com.chucklingkoala.emuassistant

import java.util.Locale
import kotlin.math.ceil

internal const val GIB4 = 4294967296L

/** [there]: the size of the file the destination already has. It stays, and only its details are imported. */
internal data class Pick(val source: String, val relative: String, val bytes: Long, val there: Long? = null)
/** [bytes] counts what is still to be copied. */
internal data class Batch(val items: List<Pick>, val bytes: Long) {
    val todo = items.filter { it.there == null }
    val same = items.filter { it.there == it.bytes }
    /** Different here, so they stay. */
    val kept = items.filter { it.there != null && it.there != it.bytes }
}

/** Where a path of the drive goes below the ROM folder of this device. */
internal fun placeOf(path: String, romRoot: String?, pspRoot: String?): String = pspRelative(path, pspRoot)
    ?: if (!romRoot.isNullOrBlank() && path.startsWith("$romRoot/", true)) path.drop(romRoot.length + 1) else path

internal fun planBatch(paths: List<String>, romRoot: String?, pspRoot: String? = null,
                       there: (String) -> Long? = { null }, size: (String) -> Long): Batch {
    require(paths.isNotEmpty()) { "Select at least one game." }
    val destinations = mutableSetOf<String>()
    var total = 0L
    val picks = paths.distinct().map { path ->
        val relative = placeOf(path, romRoot, pspRoot)
        require(relative.split('/').all { name ->
            name.isNotBlank() && !name.startsWith('.') && name.none { it.isISOControl() || it in "\\:" }
        }) { "Unsupported destination path." }
        require(destinations.add(relative.lowercase())) { "Duplicate destination in selection." }
        val bytes = size(path)
        require(bytes >= 0)
        val existing = there(relative)
        if (existing == null) total = Math.addExact(total, bytes)
        Pick(path, relative, bytes, existing)
    }
    return Batch(picks, total)
}

internal data class TransferStats(val fraction: Float, val mibPerSecond: Double, val eta: Long?)

internal fun measure(total: Long, completed: Long, size: Long, current: Long,
                     verifying: Boolean, elapsedMs: Long): TransferStats {
    require(total >= 0 && size in 0..total && completed in 0..(total - size) && current in 0..size)
    // Count the destination reread as a second pass. Use doubles before doubling a 64-bit size.
    val done = completed * 2.0 + (if (verifying) size else 0L) + current
    val work = total * 2.0
    val rate = if (elapsedMs > 0) done * 1000.0 / elapsedMs else 0.0
    val eta = if (rate > 0 && elapsedMs >= 500) ceil((work - done) / rate).toLong() else null
    return TransferStats(if (work == 0.0) 1f else (done / work).toFloat(), rate / 1048576, eta)
}

/** Written like the Windows app does. */
internal fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    var value = bytes / 1024.0
    var unit = 0
    while (value >= 1024 && unit < 3) { value /= 1024; unit++ }
    return "%.1f %s".format(Locale.ROOT, value, listOf("KB", "MB", "GB", "TB")[unit])
}
