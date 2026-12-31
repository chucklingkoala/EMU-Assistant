package com.chucklingkoala.emuassistant.usb

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.OutputStream

data class Entry(val name: String, val directory: Boolean, val size: Long = 0)
data class Console(val name: String, val title: String, val path: String, val gamelist: String? = null,
                   val media: String? = null, val files: Long = 0, val bytes: Long = 0)
data class ExportInfo(val complete: Boolean, val systems: Int, val romFolder: String?, val consoles: List<Console>)

class NtfsVolume internal constructor(private val disk: Disk, private val partition: Partition) {
    private val length = Math.multiplyExact(partition.count, disk.blockSize.toLong())
    private val cache = object : LinkedHashMap<Long, ByteArray>(128, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Long, ByteArray>?) = size > 64
    }

    // Called by the Rust reader on the same I/O thread. Cache pages relative to this partition.
    fun readAt(offset: Long, size: Int): ByteArray {
        require(size in 1..65536 && offset in 0..(length - size)) { "Read outside NTFS partition." }
        val result = ByteArray(size)
        var copied = 0
        while (copied < size) {
            val at = offset + copied
            val page = at / 65536 * 65536
            val data = cache.getOrPut(page) {
                val count = minOf(length - page, 65536L).toInt() / disk.blockSize
                disk.blocks(partition.start + page / disk.blockSize, count)
            }
            val skip = (at - page).toInt()
            val n = minOf(data.size - skip, size - copied)
            check(n > 0) { "Incomplete USB page." }
            data.copyInto(result, copied, skip, skip + n)
            copied += n
        }
        return result
    }

    private external fun access(length: Long, path: String, limit: Long, output: OutputStream?): String

    fun size(path: String): Long = access(length, path, 0, null).toLong()

    fun list(path: String): List<Entry> {
        val json = JSONArray(access(length, path, -1, null))
        return List(json.length()) { i ->
            val item = json.getJSONObject(i)
            Entry(item.getString("name"), item.getBoolean("dir"), item.optLong("size"))
        }.sortedByDescending { it.directory }
    }

    fun copy(path: String, output: OutputStream, limit: Long): Long {
        require(limit >= 0)
        return access(length, path, limit, output).toLong()
    }

    fun manifest(root: List<Entry>): ExportInfo? {
        val folder = root.firstOrNull { it.directory && it.name.equals("EMUAssistant", true) } ?: return null
        val manifest = list(folder.name).firstOrNull { !it.directory && it.name.equals("manifest.json", true) }
            ?: return null
        val bytes = ByteArrayOutputStream()
        copy("${folder.name}/${manifest.name}", bytes, 8L * 1024 * 1024)
        return parseManifest(bytes.toString("UTF-8"))
    }

    fun parseManifest(text: String): ExportInfo {
        val data = JSONObject(text)
        require(data.getInt("format") == 1) { "Unsupported manifest format." }
        val catalog = data.getJSONObject("catalog")
        val romFolder = mirrorPath(catalog.getJSONObject("roots").getString("rom_dir"))
        val systems = catalog.getJSONArray("systems")
        val complete = data.getBoolean("complete")
        val consoles = if (!complete) emptyList() else (0 until systems.length()).mapNotNull { i ->
            val system = systems.getJSONObject(i)
            val path = mirrorPath(system.optString("rom_dir")) ?: return@mapNotNull null
            val name = system.optString("name").ifBlank { path.substringAfterLast('/') }
            Console(name, system.optString("fullname").ifBlank { name }, path,
                mirrorPath(system.optString("gamelist_dir")), mirrorPath(system.optString("media_dir")),
                system.optLong("rom_files"), system.optLong("rom_bytes"))
        }.distinctBy { it.path.lowercase() }.sortedBy { it.title.lowercase() }
        return ExportInfo(complete, systems.length(), romFolder, consoles)
    }

    companion object {
        fun loadReader() = System.loadLibrary("emu_ntfs")

        fun openTestImage(image: ByteArray): NtfsVolume {
            require(image.size == 2 * 1024 * 1024)
            val source = object : Disk {
                override val blockSize = 512
                override val sectors = image.size.toLong() / blockSize
                override fun read(lba: Long): ByteArray {
                    val offset = Math.toIntExact(lba * blockSize)
                    return image.copyOfRange(offset, offset + blockSize)
                }
            }
            return NtfsVolume(source, Partition(0, source.sectors))
        }
    }
}
