package com.chucklingkoala.emuassistant

import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.security.MessageDigest

class InstallerTest {
    @get:Rule val tmp = TemporaryFolder()
    private fun pick(path: String) = Pick("Games/ROMs/$path", path, 12)

    @Test fun suggestsOneAppForMultipleSystemsAndSkipsExistingAlternatives() {
        val games = listOf("psp/a.iso", "SNES/b.sfc", "nes/c.nes", "n3ds/d.cci", "unknown/e").map(::pick)
        assertEquals(listOf("PPSSPP", "RetroArch", "Azahar"), recommended(games, emptySet()).map { it.name })
        assertEquals(listOf("Azahar"), recommended(games, setOf(GOLD, "com.retroarch")).map { it.name })
        assertTrue(recommended(games, catalog.map { it.id }.toSet()).isEmpty())
        assertTrue(recommended(listOf(pick("notpsp/a.iso"), pick("anything.apk")), emptySet()).isEmpty())
    }

    @Test fun packageIdentityChecksRejectWrongAppSignerVersionAndSdk() {
        for (app in catalog) {
            assertEquals(64, app.signer.length)
            assertEquals(64, app.digest.length)
            app.checkIdentity(app.id, app.code, 29, 29, listOf(app.signer))
            fun reject(id: String = app.id, version: Long = app.code, min: Int = 29, cert: String = app.signer) {
                assertThrows(IllegalStateException::class.java) {
                    app.checkIdentity(id, version, min, 29, listOf(cert))
                }
            }
            reject(id = "another.app")
            reject(version = app.code - 1)
            reject(min = 30)
            reject(cert = "other")
        }
    }

    @Test fun truncatedOversizedAndAlteredApksAreRejected() {
        val f = tmp.newFile()
        val original = byteArrayOf(1, 2, 3)
        val item = catalog.first().copy(bytes = 3, digest = MessageDigest.getInstance("SHA-256").digest(original).hex())
        copyApk(original.inputStream(), 3, f) {}
        checkDigest(f, item)
        f.writeBytes(byteArrayOf(1, 2, 4))
        assertThrows(IllegalStateException::class.java) { checkDigest(f, item) }
        for (size in listOf(2L, 4L)) {
            assertThrows(IllegalStateException::class.java) { copyApk(original.inputStream(), size, f) {} }
        }
    }

    @Test fun validateAvailablePublisherFixtures() {
        val folder = File("../.gradle")
        catalog.forEach { item ->
            val apk = File(folder, item.filename)
            if (apk.exists()) checkDigest(apk, item)
        }
    }
}
