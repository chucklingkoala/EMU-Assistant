package com.chucklingkoala.emuassistant.usb

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.zip.CRC32

internal interface Disk {
    val sectors: Long
    val blockSize: Int
    fun read(lba: Long): ByteArray
    fun blocks(lba: Long, count: Int): ByteArray =
        ByteArray(count * blockSize).also { bytes ->
            repeat(count) { read(lba + it).copyInto(bytes, it * blockSize) }
        }
}

internal data class Partition(val start: Long, val count: Long)
private fun ByteArray.le() = ByteBuffer.wrap(this).order(ByteOrder.LITTLE_ENDIAN)
private fun ByteBuffer.uint(at: Int) = getInt(at).toLong() and 0xffffffffL
private fun ByteArray.ascii(offset: Int, size: Int) = String(this, offset, size, Charsets.US_ASCII)
private fun ByteArray.signature() = when {
    ascii(3, 8) == "NTFS    " -> "NTFS"
    ascii(3, 8) == "EXFAT   " -> "exFAT"
    ascii(3, 8) == "-FVE-FS-" -> "BitLocker"
    ascii(82, 8) == "FAT32   " -> "FAT32"
    ascii(54, 8) == "FAT16   " -> "FAT16"
    else -> null
}

internal fun Disk.inspect(ntfs: MutableList<Partition> = mutableListOf(), log: (String) -> Unit) {
    val first = read(0)
    check(first.contentEquals(read(0))) { "Sector zero changed between reads. Reconnect the drive." }
    log("Sector zero matched on two reads.")
    val whole = first.signature()
    if (whole != null) {
        if (whole == "NTFS") ntfs.add(Partition(0, sectors))
        log("Whole disk · $whole signature")
        return
    }
    if (first[510] != 0x55.toByte() || first[511] != 0xaa.toByte()) {
        log("Unrecognised partition table.")
        return
    }
    val entries = (446..494 step 16).filter { first[it + 4].toInt() != 0 }
    if (entries.any { first[it + 4] == 0xee.toByte() }) {
        log("GPT protective MBR")
        inspectGpt(ntfs, log)
    } else {
        log("MBR · ${entries.size} primary entries")
        for (at in entries) {
            val start = first.le().uint(at + 8)
            val count = first.le().uint(at + 12)
            require(start in 1 until sectors && count in 1..(sectors - start)) { "Invalid MBR partition range." }
            describe((at - 446) / 16 + 1, start, count, ntfs, log)
        }
    }
}

private fun Disk.describe(index: Int, start: Long, count: Long, ntfs: MutableList<Partition>, log: (String) -> Unit) {
    val type = read(start).signature() ?: "Unknown"
    if (type == "NTFS") ntfs.add(Partition(start, count))
    log("#$index · $type · LBA $start · $count sectors")
}

private fun Disk.inspectGpt(ntfs: MutableList<Partition>, log: (String) -> Unit) {
    val raw = read(1)
    val h = raw.le()
    val size = h.getInt(12)
    require(raw.ascii(0, 8) == "EFI PART" && size in 92..blockSize) { "Invalid GPT header." }
    val checksum = h.uint(16)
    h.putInt(16, 0)
    require(CRC32().apply { update(raw, 0, size) }.value == checksum) { "GPT header checksum failed." }
    val low = h.getLong(40)
    val high = h.getLong(48)
    val start = h.getLong(72)
    val count = h.getInt(80)
    val stride = h.getInt(84)
    require(count in 1..1024 && stride in 128..4096 && count * stride <= 256 * 1024) {
        "GPT table exceeds prototype limits."
    }
    val table = ByteArray(count * stride)
    val blocks = (table.size + blockSize - 1) / blockSize
    require(low in 3 until sectors && high in low until sectors && start in 2..(low - blocks)) {
        "Invalid GPT table range."
    }
    repeat(blocks) { i ->
        val at = i * blockSize
        read(start + i).copyInto(table, at, 0, minOf(blockSize, table.size - at))
    }
    require(CRC32().apply { update(table) }.value == h.uint(88)) { "GPT table checksum failed." }
    val entries = table.le()
    var found = 0
    repeat(count) { i ->
        val at = i * stride
        if (entries.getLong(at) == 0L && entries.getLong(at + 8) == 0L) return@repeat
        val first = entries.getLong(at + 32)
        val last = entries.getLong(at + 40)
        require(first in low..high && last in first..high) { "Invalid range for partition ${i + 1}." }
        if (++found <= 16) describe(i + 1, first, last - first + 1, ntfs, log)
    }
    log("GPT · $found partitions · checksums verified" + if (found > 16) " · showing first 16" else "")
}
