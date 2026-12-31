package com.chucklingkoala.emuassistant.usb

import java.nio.ByteBuffer
import java.nio.ByteOrder

internal interface BulkPipe {
    fun sendCommand(packet: ByteArray)
    fun receive(buffer: ByteArray): Int
    /** Brings the drive back to waiting for a command. */
    fun recover()
}

/** The two sides may no longer agree on what comes next, so the pipe has to recover first. */
internal class TransferFailed(message: String) : IllegalStateException(message)

private const val TRIES = 3

/**
 * Fills [buffer] with transfers of at most 16 KiB. For a larger one the kernel needs its memory in one
 * piece, and a long copy leaves that memory in fragments: 64 KiB failed on an Odin after 7 GB.
 */
internal fun receiveInParts(buffer: ByteArray, transfer: (offset: Int, length: Int) -> Int): Int {
    var done = 0
    while (done < buffer.size) {
        val want = minOf(buffer.size - done, 16384)
        val n = transfer(done, want)
        if (n < 0) throw TransferFailed("The drive did not answer. Check the cable and power, then plug it in again.")
        done += n
        // a short part ends the data
        if (n < want) break
    }
    return done
}

// USB Mass Storage Bulk-Only Transport, LUN 0. Only data-in commands are implemented.
internal class BulkDisk(private val pipe: BulkPipe) : Disk {
    private var tag = 0
    override val sectors: Long
    override val blockSize: Int

    init {
        val capacity = command(ByteArray(10).apply { this[0] = 0x25 }, 8)
        var last = capacity.int.toLong() and 0xffffffffL
        blockSize = if (last == 0xffffffffL) {
            // Some bridges return only 16 bytes. We use the first 12 for the last LBA and block size.
            val extended = command(ByteArray(16).apply {
                this[0] = 0x9e.toByte()
                this[1] = 0x10
                this[13] = 32
            }, 32, minimum = 12)
            last = extended.long
            extended.int
        } else capacity.int
        require(blockSize in listOf(512, 1024, 2048, 4096)) { "Unsupported sector size: $blockSize" }
        require(last in 1 until Long.MAX_VALUE / blockSize) { "Invalid drive capacity." }
        sectors = last + 1
    }

    override fun read(lba: Long) = blocks(lba, 1)

    override fun blocks(lba: Long, count: Int): ByteArray {
        require(count in 1..(65536 / blockSize) && lba in 0..(sectors - count)) { "Invalid disk range." }
        val cdb = if (lba + count - 1 <= 0xffffffffL) {
            ByteBuffer.allocate(10).put(0x28).put(0).putInt(lba.toInt()).put(0).putShort(count.toShort())
        } else {
            ByteBuffer.allocate(16).put(0x88.toByte()).put(0).putLong(lba).putInt(count)
        }
        return command(cdb.array(), count * blockSize).array()
    }

    // Only reads are sent, so one that failed can simply be sent again.
    private fun command(cdb: ByteArray, size: Int, minimum: Int = size): ByteBuffer {
        repeat(TRIES - 1) {
            try {
                return attempt(cdb, size, minimum)
            } catch (e: TransferFailed) {
                pipe.recover()
            }
        }
        return attempt(cdb, size, minimum)
    }

    private fun attempt(cdb: ByteArray, size: Int, minimum: Int): ByteBuffer {
        val packet = ByteBuffer.allocate(31).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(0x43425355).putInt(++tag).putInt(size)
            .put(0x80.toByte()).put(0).put(cdb.size.toByte()).put(cdb)
        pipe.sendCommand(packet.array())
        val data = ByteArray(size)
        val received = pipe.receive(data)
        val status = ByteArray(13)
        if (pipe.receive(status) != 13) throw TransferFailed("Incomplete USB status.")
        val csw = ByteBuffer.wrap(status).order(ByteOrder.LITTLE_ENDIAN)
        if (csw.int != 0x53425355 || csw.int != tag) throw TransferFailed("Invalid USB status or command tag.")
        val residue = csw.int
        val code = csw.get().toInt()
        if (code == 1 && cdb[0].toInt() != 3) {
            val sense = command(byteArrayOf(3, 0, 0, 0, 18, 0), 18)
            error("SCSI command failed. Sense %02X / %02X / %02X. Reconnect and retry."
                .format(sense[2].toInt() and 15, sense[12], sense[13]))
        }
        if (code != 0 || received !in minimum..size || residue != 0 && residue != size - received) throw TransferFailed(
            "USB command %02X failed (status $code, $received of $size bytes, residue $residue).".format(cdb[0]))
        return ByteBuffer.wrap(data, 0, received)
    }
}
