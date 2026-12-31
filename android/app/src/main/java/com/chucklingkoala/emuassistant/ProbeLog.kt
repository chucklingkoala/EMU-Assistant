package com.chucklingkoala.emuassistant

import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.time.Instant

internal class ProbeLog(directory: File, private val limit: Long = 128 * 1024L) {
    private val current = File(directory, "usb-probe.log")
    private val previous = File(directory, "usb-probe.previous.log")

    // Called in order on a single worker. Rotate between probes, keeping retries together.
    fun append(message: String, newSession: Boolean = false) {
        if (newSession && current.length() >= limit) {
            Files.move(current.toPath(), previous.toPath(), REPLACE_EXISTING)
        }
        val text = message.replace(Regex("[\\p{Cntrl}]"), " ")
        current.appendText("${Instant.now()}  $text\n")
    }
}
