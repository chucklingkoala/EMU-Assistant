package com.chucklingkoala.emuassistant

import kotlin.math.ceil

internal const val GIB4 = 4294967296L

internal data class Pick(val source: String, val relative: String, val bytes: Long)
internal data class Batch(val items: List<Pick>, val bytes: Long)

internal fun planBatch(paths: List<String>, romRoot: String?, pspRoot: String? = null, size: (String) -> Long): Batch {
    require(paths.isNotEmpty()) { "Select at least one game." }
    val destinations = mutableSetOf<String>()
    var total = 0L
    val picks = paths.distinct().map { path ->
        val relative = pspRelative(path, pspRoot) ?: if (!romRoot.isNullOrBlank() && path.startsWith("$romRoot/", true))
            path.drop(romRoot.length + 1) else path
        require(relative.split('/').all { name ->
            name.isNotBlank() && !name.startsWith('.') && name.none { it.isISOControl() || it in "\\:" }
        }) { "Unsupported destination path." }
        require(destinations.add(relative.lowercase())) { "Duplicate destination in selection." }
        val bytes = size(path)
        require(bytes >= 0)
        total = Math.addExact(total, bytes)
        Pick(path, relative, bytes)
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

internal fun formatBytes(bytes: Long) = when {
    bytes >= 1073741824L -> "%.2f GiB".format(bytes / 1073741824.0)
    bytes >= 1048576 -> "%.1f MiB".format(bytes / 1048576.0)
    bytes >= 1024 -> "%.1f KiB".format(bytes / 1024.0)
    else -> "$bytes B"
}
