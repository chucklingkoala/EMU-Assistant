package com.chucklingkoala.emuassistant

import android.net.Uri
import android.content.Context
import android.os.Environment
import com.chucklingkoala.emuassistant.usb.NtfsVolume
import java.io.OutputStream
import java.io.InputStream
import java.security.MessageDigest

internal fun copyVerified(
    planned: Long, openOutput: () -> OutputStream, openInput: () -> InputStream,
    copy: (OutputStream) -> Long, progress: (Long, Boolean) -> Unit
): String {
    val hash = MessageDigest.getInstance("SHA-256")
    var written = 0L
    val expected = openOutput().use { stream ->
        copy(object : OutputStream() {
            override fun write(b: Int) = error("Expected a block")
            override fun write(data: ByteArray, off: Int, len: Int) {
                check(len.toLong() <= planned - written) { "Source grew during copy." }
                stream.write(data, off, len)
                hash.update(data, off, len)
                written += len
                progress(written, false)
            }
        })
    }
    check(written == expected && expected == planned) { "Copy length mismatch." }
    val sourceHash = hash.digest()
    var verified = 0L
    openInput().use { input ->
        val buf = ByteArray(128 * 1024)
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            check(n > 0 && n.toLong() <= expected - verified) { "Unexpected destination length." }
            hash.update(buf, 0, n)
            verified += n
            progress(verified, true)
        }
    }
    check(verified == expected && hash.digest().contentEquals(sourceHash)) { "Verification failed." }
    progress(verified, true)
    return "Verified $written bytes · SHA-256 " + sourceHash.joinToString("") { "%02x".format(it) }
}

internal fun importFile(
    context: Context, volume: NtfsVolume, path: String, testOnly: Boolean = false,
    tree: Uri? = null, relative: String = path.substringAfterLast('/'),
    planned: Long = volume.size(path),
    progress: (Long, Boolean) -> Unit
): String {
    val name = path.substringAfterLast('/')
    require(name.isNotBlank() && !name.startsWith('.') && name.none { it.isISOControl() || it in "\\:" })
    val resolver = context.contentResolver
    val staged = stageFile(resolver, tree, relative)
    val uri = staged.uri
    try {
        val available = if (tree != null) planned else
            (Environment.getExternalStorageDirectory().usableSpace - 64L * 1024 * 1024).coerceAtLeast(0)
        check(planned <= available) { "Insufficient space in Downloads." }
        val result = copyVerified(planned, { checkNotNull(resolver.openOutputStream(uri)) },
            { checkNotNull(resolver.openInputStream(uri)) }, { volume.copy(path, it, planned) }, progress)
        if (testOnly) discard(resolver, uri, tree != null) else staged.publish()
        return result
    } catch (failure: Exception) {
        runCatching { discard(resolver, uri, tree != null) }
        throw failure
    }
}
