package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Test
import java.io.*

class BatchTest {
    @Test fun separateSystemsKeepSameNamedFilesAndDeduplicateSelections() {
        val a = "Games/ROMs/psx/game.bin"
        val b = "Games/ROMs/saturn/game.bin"
        val batch = planBatch(listOf(a, b, a), "Games/ROMs") { GIB4 + 3 }
        assertEquals(listOf("psx/game.bin", "saturn/game.bin"), batch.items.map { it.relative })
        assertEquals(8589934598L, batch.bytes)
    }

    @Test fun filesTheDeviceHasStayAndAreNotCounted() {
        val here = mapOf("snes/same.zip" to 7L, "snes/other.zip" to 8L)
        val batch = planBatch(listOf("ROMs/snes/same.zip", "ROMs/snes/other.zip", "ROMs/snes/new.zip"), "ROMs", null, here::get) { 7 }
        assertEquals(listOf("snes/new.zip") to 7L, batch.todo.map { it.relative } to batch.bytes)
        assertEquals("snes/same.zip" to "snes/other.zip", batch.same.single().relative to batch.kept.single().relative)
    }

    @Test fun sizesReadLikeTheWindowsApp() {
        assertEquals(listOf("1023 B", "1.0 KB", "1.7 GB", "3.6 TB"),
            listOf(1023L, 1024L, 1793032192L, 4000000000000L).map(::formatBytes))
    }

    @Test fun rejectCollisionsAndTraversalBeforeWriting() {
        for (paths in listOf(listOf("a", "A"), listOf("a/../b"), listOf("/root"), emptyList())) {
            assertThrows(IllegalArgumentException::class.java) { planBatch(paths, null) { 1 } }
        }
        assertThrows(ArithmeticException::class.java) { planBatch(listOf("a", "b"), null) { Long.MAX_VALUE } }
    }

    @Test fun fullDestinationIsRejectedButUnknownSpaceIsNot() {
        val reserve = 64L * 1024 * 1024
        assertEquals(0L, spaceShortage(GIB4, GIB4 + reserve))
        assertEquals(1L, spaceShortage(GIB4 + 1, GIB4 + reserve))
        assertEquals(GIB4, spaceShortage(GIB4, reserve - 1))
        assertEquals(0L, spaceShortage(GIB4, null))
        requireSpace(GIB4, null)
        assertThrows(IllegalStateException::class.java) { requireSpace(GIB4, GIB4) }
    }

    @Test fun progressIncludesVerificationAndUsesLongByteCounts() {
        val half = measure(GIB4, 0, GIB4, GIB4, false, 64000)
        assertEquals(0.5f, half.fraction)
        assertEquals(64.0, half.mibPerSecond, 0.001)
        assertEquals(64L, half.eta)
        assertEquals(0.75f, measure(GIB4 * 2, GIB4, GIB4, GIB4, false, 1500).fraction)
        assertEquals(1f, measure(GIB4, 0, GIB4, GIB4, true, 1500).fraction)
        assertNull(measure(1, 0, 1, 0, false, 0).eta)
        assertEquals(1f, measure(0, 0, 0, 0, true, 0).fraction)
    }

    @Test fun failedReadbackOrCancellationPreventsSuccess() {
        val data = byteArrayOf(1, 2, 3)
        for (read in listOf(byteArrayOf(1), byteArrayOf(1,2,4), byteArrayOf(1,2,3,4))) {
            assertThrows(IllegalStateException::class.java) {
                copyVerified(3, { ByteArrayOutputStream() }, { read.inputStream() },
                    { it.write(data); 3L }) { _, _ -> }
            }
        }
        assertThrows(InterruptedIOException::class.java) {
            copyVerified(3, { ByteArrayOutputStream() }, { error("Should not verify") },
                { it.write(data); 3L }) { _, _ -> throw InterruptedIOException() }
        }
    }

    @Test fun streamsFourGiBPlus17WithoutCreatingLargeFiles() {
        val length = GIB4 + 17
        val block = ByteArray(128 * 1024) { it.toByte() }
        var written = 0L
        val sink = object : OutputStream() {
            override fun write(b: Int) = error("Use block writes")
            override fun write(b: ByteArray, off: Int, len: Int) { written += len }
        }
        val input = object : InputStream() {
            var remaining = length
            override fun read() = error("Use block reads")
            override fun read(b: ByteArray, off: Int, len: Int): Int {
                if (remaining == 0L) return -1
                val n = minOf(remaining, len.toLong(), block.size.toLong()).toInt()
                block.copyInto(b, off, 0, n)
                remaining -= n
                return n
            }
        }
        var verified = 0L
        val result = copyVerified(length, { sink }, { input }, { stream ->
            repeat(32768) { stream.write(block) }
            stream.write(block, 0, 17)
            length
        }) { count, verify -> if (verify) verified = count }
        assertEquals(length, written)
        assertEquals(length, verified)
        assertTrue(result.contains("4294967313 bytes"))
    }
}
