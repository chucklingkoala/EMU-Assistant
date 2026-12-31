package com.chucklingkoala.emuassistant.usb

import org.junit.Assert.*
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder.*
import java.util.zip.CRC32

class DiskTest {
    @Test fun exclusiveAccessRejectsActiveOrUncertainVolumes() {
        assertTrue(canDetach(emptyList()))
        assertTrue(canDetach(listOf("unmounted", "unmountable")))
        for (state in listOf("mounted", "mounted_ro", "checking", "ejecting", "unknown", "other")) {
            assertFalse(canDetach(listOf("unmounted", state)))
        }
    }

    private class Image : Disk {
        override val sectors = 0x200000000L
        override val blockSize = 512
        val data = mutableMapOf<Long, ByteArray>()
        val reads = mutableListOf<Long>()
        fun sector(at: Long) = ByteBuffer.wrap(data.getOrPut(at) { ByteArray(512) }).order(LITTLE_ENDIAN)
        override fun read(lba: Long): ByteArray {
            reads.add(lba)
            return data.getValue(lba).clone()
        }
        fun mbr(type: Int, start: Int) {
            sector(0).putShort(510, 0xaa55.toShort()).put(450, type.toByte())
                .putInt(454, start).putInt(458, 128)
        }
        fun gpt() {
            mbr(0xee, 1)
            val start = 0x100000001L
            val entries = sector(2).putLong(1L).putLong(32, start).putLong(40, start + 10)
            sector(start).apply { position(3) }.put("NTFS    ".toByteArray())
            val h = sector(1).put("EFI PART".toByteArray()).putInt(12, 92)
                .putLong(40, 34).putLong(48, sectors - 34).putLong(72, 2)
                .putInt(80, 4).putInt(84, 128)
                .putInt(88, CRC32().apply { update(entries.array()) }.value.toInt())
            h.putInt(16, CRC32().apply { update(h.array(), 0, 92) }.value.toInt())
        }
    }

    @Test fun unsignedMbrStart() {
        val image = Image()
        image.mbr(7, Int.MIN_VALUE)
        image.sector(2147483648L).apply { position(3) }.put("EXFAT   ".toByteArray())
        val report = mutableListOf<String>()
        image.inspect { report.add(it) }
        assertTrue(report.last().contains("exFAT · LBA 2147483648"))
    }

    @Test fun gptAboveTwoTiB() {
        val image = Image()
        image.gpt()
        val report = mutableListOf<String>()
        val partitions = mutableListOf<Partition>()
        image.inspect(partitions) { report.add(it) }
        assertEquals(listOf(Partition(4294967297L, 11)), partitions)
        assertTrue(report.any { "NTFS · LBA 4294967297" in it })
        assertEquals(listOf(0L, 0L, 1L, 2L, 4294967297L), image.reads)
    }

    @Test fun partitionCacheClampsLastPageAndCrossesBoundaries() {
        val image = Image()
        val first = 4294967297L
        for (i in 0..128) image.sector(first + i).array().fill(i.toByte())
        val volume = NtfsVolume(image, Partition(first, 129))
        assertArrayEquals(byteArrayOf(127, -128), volume.readAt(65535, 2))
        assertArrayEquals(byteArrayOf(-128), volume.readAt(129 * 512L - 1, 1))
        assertEquals((first..first + 128).toList(), image.reads)
        assertThrows(IllegalArgumentException::class.java) { volume.readAt(129 * 512L, 1) }
        assertThrows(IllegalArgumentException::class.java) { volume.readAt(-1, 1) }
    }

    @Test fun rejectsDamagedTableBeforeReadingPartition() {
        val image = Image()
        image.gpt()
        image.sector(2).put(7, 1)
        assertThrows(IllegalArgumentException::class.java) { image.inspect {} }
        assertEquals(listOf(0L, 0L, 1L, 2L), image.reads)
    }

    @Test fun rejectsZeroStart() {
        val image = Image()
        image.mbr(7, 0)
        assertThrows(IllegalArgumentException::class.java) { image.inspect {} }
        assertEquals(listOf(0L, 0L), image.reads)
    }

    private class Pipe(
        val large: Boolean = false,
        val badTag: Boolean = false,
        val capacityBytes: Int = 32,
        val capacityResidue: Int = 0,
        val shortSector: Boolean = false,
        var failures: Int = 0
    ) : BulkPipe {
        var recovered = 0
        override fun recover() { recovered++ }
        val commands = mutableListOf<Int>()
        lateinit var packet: ByteBuffer
        override fun sendCommand(packet: ByteArray) {
            assertEquals(31, packet.size)
            this.packet = ByteBuffer.wrap(packet).order(LITTLE_ENDIAN)
            assertEquals(0x43425355, this.packet.int)
            assertEquals(0x80.toByte(), packet[12])
            commands.add(packet[15].toInt() and 255)
        }
        override fun receive(buffer: ByteArray): Int {
            val b = ByteBuffer.wrap(buffer)
            if (buffer.size == 13) {
                b.order(LITTLE_ENDIAN).putInt(0x53425355).putInt(if (badTag) 0 else packet.getInt(4))
                if (commands.last() == 0x9e) b.putInt(capacityResidue)
            } else {
                assertEquals(packet.getInt(8), buffer.size)
                if (commands.last() == 0x28 && failures-- > 0) throw TransferFailed("No memory")
                when (commands.last()) {
                    0x25 -> b.putInt(if (large) -1 else 4095).putInt(512)
                    0x9e -> {
                        b.putLong(0x200000000L).putInt(4096)
                        return capacityBytes
                    }
                    0x28 -> assertEquals(42, packet.duplicate().order(BIG_ENDIAN).getInt(17))
                    0x88 -> assertEquals(0x100000001L, packet.duplicate().order(BIG_ENDIAN).getLong(17))
                    else -> fail("Unexpected command")
                }
                if (shortSector && buffer.size >= 512) return buffer.size / 2
            }
            return buffer.size
        }
    }

    @Test fun read10AndBounds() {
        val pipe = Pipe()
        val disk = BulkDisk(pipe)
        assertEquals(512, disk.read(42).size)
        assertThrows(IllegalArgumentException::class.java) { disk.read(4096) }
        assertEquals(listOf(0x25, 0x28), pipe.commands)
    }

    @Test fun extendedCapacityAndRead16() {
        val pipe = Pipe(large = true)
        assertEquals(4096, BulkDisk(pipe).read(0x100000001L).size)
        assertEquals(listOf(0x25, 0x9e, 0x88), pipe.commands)
    }

    @Test fun rejectsWrongStatusTag() {
        assertThrows(IllegalStateException::class.java) { BulkDisk(Pipe(badTag = true)) }
    }

    @Test fun ugreenShortCapacityStillAllowsSectorReads() {
        for (residue in listOf(0, 16)) {
            val disk = BulkDisk(Pipe(large = true, capacityBytes = 16, capacityResidue = residue))
            assertEquals(0x200000001L, disk.sectors)
            assertEquals(4096, disk.read(42).size)
        }
    }

    @Test fun rejectsTruncatedCapacityAndInconsistentResidue() {
        assertThrows(IllegalStateException::class.java) { BulkDisk(Pipe(large = true, capacityBytes = 11)) }
        assertThrows(IllegalStateException::class.java) {
            BulkDisk(Pipe(large = true, capacityBytes = 16, capacityResidue = 24))
        }
    }

    @Test fun aFailedReadRecoversAndIsSentAgain() {
        val pipe = Pipe(failures = 2)
        val disk = BulkDisk(pipe)
        assertEquals(512, disk.read(42).size)
        assertEquals(2 to listOf(0x25, 0x28, 0x28, 0x28), pipe.recovered to pipe.commands)
        pipe.failures = 3
        assertThrows(TransferFailed::class.java) { disk.read(42) }
        // the next read works again
        pipe.failures = 0
        assertEquals(512, disk.read(42).size)
    }

    @Test fun readsInPartsTheKernelAlwaysHasMemoryFor() {
        fun parts(size: Int, answer: (Int) -> Int): Pair<Int, List<Pair<Int, Int>>> {
            val asked = mutableListOf<Pair<Int, Int>>()
            return receiveInParts(ByteArray(size)) { offset, length -> asked += offset to length; answer(length) } to asked
        }
        assertEquals(65536 to listOf(0 to 16384, 16384 to 16384, 32768 to 16384, 49152 to 16384), parts(65536) { it })
        assertEquals(16 to listOf(0 to 32), parts(32) { 16 })
        assertEquals(13 to listOf(0 to 13), parts(13) { it })
        assertThrows(TransferFailed::class.java) { parts(512) { -1 } }
    }

    @Test fun stillRejectsPartialSectors() {
        val disk = BulkDisk(Pipe(shortSector = true))
        assertThrows(IllegalStateException::class.java) { disk.read(42) }
    }
}
