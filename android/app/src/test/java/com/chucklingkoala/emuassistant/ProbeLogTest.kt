package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ProbeLogTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun keepsFailedProbesAndRetriesAcrossRestarts() {
        val log = ProbeLog(folder.root)
        log.append("Probe started", true)
        log.append("Interface busy")
        log.append("Retrying")
        log.append("Stopped · read failed")
        ProbeLog(folder.root).append("App opened", true)
        assertEquals(listOf("Probe started", "Interface busy", "Retrying", "Stopped · read failed", "App opened"),
            folder.root.resolve("usb-probe.log").readLines().map { it.substringAfter("  ") })
    }

    @Test fun rotationKeepsOnlyOnePreviousFileAndNeverSplitsARetry() {
        val log = ProbeLog(folder.root, 1)
        log.append("first", true)
        log.append("second", true)
        log.append("retry")
        log.append("third", true)
        assertEquals(2, folder.root.listFiles()!!.size)
        val previous = folder.root.resolve("usb-probe.previous.log").readText()
        assertTrue("second" in previous && "retry" in previous && "first" !in previous)
        assertTrue("third" in folder.root.resolve("usb-probe.log").readText())
    }

    @Test fun deviceNamesCannotAddFakeReportLines() {
        ProbeLog(folder.root).append("USB\r\nStopped")
        assertEquals(1, folder.root.resolve("usb-probe.log").readLines().size)
    }
}
