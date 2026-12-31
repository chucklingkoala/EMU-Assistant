package com.chucklingkoala.emuassistant

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.FileProvider
import com.chucklingkoala.emuassistant.usb.NtfsVolume
import java.io.File
import java.io.InputStream
import java.net.URL
import java.security.MessageDigest
import java.util.zip.ZipFile
import javax.net.ssl.HttpsURLConnection

class ApkProvider : FileProvider()

internal fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

internal fun checkDigest(file: File, app: Emulator) {
    check(file.length() == app.bytes) { "Unexpected APK size." }
    val digest = MessageDigest.getInstance("SHA-256")
    file.inputStream().use { stream ->
        val buffer = ByteArray(128 * 1024)
        while (true) {
            val count = stream.read(buffer)
            if (count < 0) break
            digest.update(buffer, 0, count)
        }
    }
    check(digest.digest().hex() == app.digest) { "APK checksum mismatch. Installation blocked." }
}

@Suppress("DEPRECATION")
internal fun validateApk(context: Context, app: Emulator, file: File) {
    checkDigest(file, app)
    val pkg = checkNotNull(context.packageManager.getPackageArchiveInfo(
        file.absolutePath, PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES
    )) { "Cannot inspect APK." }
    // Some Android versions omit signingInfo for APK archives. Require the same pin either way.
    val signers = pkg.signingInfo?.apkContentsSigners ?: pkg.signatures
    check(!signers.isNullOrEmpty()) { "Android did not return APK signing certificates." }
    val certificates = signers.map {
        MessageDigest.getInstance("SHA-256").digest(it.toByteArray()).hex()
    }
    app.checkIdentity(pkg.packageName, pkg.longVersionCode, checkNotNull(pkg.applicationInfo).minSdkVersion,
        Build.VERSION.SDK_INT, certificates)
    ZipFile(file).use { apk ->
        check(apk.entries().asSequence().any { entry ->
            entry.name.startsWith("lib/arm64-v8a/") && entry.name.endsWith(".so")
        } && "arm64-v8a" in Build.SUPPORTED_ABIS) { "This build requires ARM64." }
    }
}

internal fun Context.cachedApk(app: Emulator) = File(cacheDir, "verified-apks/${app.digest}.apk")

private fun download(app: Emulator, target: File, progress: (Long) -> Unit) {
    var url = URL(app.url)
    repeat(5) {
        check(url.protocol == "https" && (url.host == URL(app.url).host ||
            (app.url.startsWith("https://github.com/") && url.host == "release-assets.githubusercontent.com"))) {
            "Unexpected APK download host."
        }
        val connection = url.openConnection() as HttpsURLConnection
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = 15000
            connection.readTimeout = 30000
            when (val code = connection.responseCode) {
                301, 302, 303, 307, 308 -> url = URL(url, checkNotNull(connection.getHeaderField("Location")))
                200 -> {
                    connection.inputStream.use { input -> copyApk(input, app.bytes, target, progress) }
                    return
                }
                else -> error("Publisher returned HTTP $code.")
            }
        } finally {
            connection.disconnect()
        }
    }
    error("Too many download redirects.")
}

internal fun copyApk(input: InputStream, size: Long, target: File, progress: (Long) -> Unit) {
    target.outputStream().use { out ->
        val buf = ByteArray(128 * 1024)
        var total = 0L
        var next = 0L
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            total += n
            check(total <= size) { "APK exceeds the expected size." }
            out.write(buf, 0, n)
            if (total >= next) {
                progress(total)
                next = total + 524288
            }
        }
        check(total == size) { "Incomplete APK download." }
    }
}

internal fun prepareApk(context: Context, app: Emulator, usb: NtfsVolume? = null,
                        progress: (Long) -> Unit = {}): File {
    val apk = context.cachedApk(app)
    if (apk.isFile) {
        try {
            validateApk(context, app, apk)
            return apk
        } catch (e: Exception) {
            apk.delete()
            throw e
        }
    }
    check(context.cacheDir.usableSpace > app.bytes * 2) { "Not enough internal space for the APK." }
    val temp = File.createTempFile("emulator-", ".apk", context.cacheDir)
    try {
        if (usb != null) {
            temp.outputStream().use { usb.copy("EMUAssistant/apks/${app.filename}", it, app.bytes) }
        } else download(app, temp, progress)
        validateApk(context, app, temp)
        apk.parentFile?.mkdirs()
        check(temp.renameTo(apk)) { "Unable to cache verified APK." }
        return apk
    } finally {
        temp.delete()
    }
}

// A temporary read grant exposes this single verified cache file to Android's installer.
@Suppress("DEPRECATION")
internal fun installIntent(context: Context, app: Emulator): Intent {
    check(context.installed(*app.packages) == null) { "Already installed." }
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.install", context.cachedApk(app))
    return Intent(Intent.ACTION_INSTALL_PACKAGE, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        .putExtra(Intent.EXTRA_RETURN_RESULT, true)
}
