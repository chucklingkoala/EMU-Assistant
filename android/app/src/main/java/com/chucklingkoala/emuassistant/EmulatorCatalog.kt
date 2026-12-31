package com.chucklingkoala.emuassistant

internal data class Emulator(
    val name: String, val label: String, val systems: Set<String>,
    val id: String, val version: String, val code: Long,
    val source: String, val url: String, val bytes: Long, val digest: String, val signer: String,
    val alternate: String? = null
) {
    val filename get() = url.substringAfterLast('/')
    val packages get() = listOfNotNull(id, alternate).toTypedArray()
}

// Deliberately fixed releases. Replace all identity fields together after reviewing a new build.
internal val catalog = listOf(
    Emulator("PPSSPP", "PSP", setOf("psp"), PPSSPP, "2.0.2", 200020000,
        "ppsspp.org", "https://www.ppsspp.org/files/2_0_2/ppsspp.apk", 47405076,
        "ffe8d642fcdfc0e3e5cbeb121ec8fa9874b5060f636600f3b0fc5f32b14e194a",
        "c5342629df16762391907b3297aad122b4c1a8a9e608dfb94217a08e3bbf13a2", GOLD),
    Emulator("RetroArch", "NES, SNES, Game Boy, Mega Drive, PS1 and more · cores required",
        setOf("nes", "snes", "gb", "gbc", "gba", "megadrive", "genesis", "mastersystem",
            "gamegear", "psx", "sfc", "famicom", "pcengine", "atari2600", "ngp", "ngpc"),
        "com.retroarch.aarch64", "1.22.2", 1763607214,
        "Libretro", "https://buildbot.libretro.com/stable/1.22.2/android/RetroArch_aarch64.apk", 183956821,
        "7bd5d208dfe93cc8e2ea6c04608948ce1a045980f160a58ca2d0993aa20ad213",
        "d7a5eab30902c9b2775af6fb4eac2d294a64634fb47dd1382bc3ac5bf669982e", "com.retroarch"),
    Emulator("Azahar", "Nintendo 3DS · vanilla", setOf("n3ds", "3ds"),
        "org.azahar_emu.azahar", "2127.1.1", 34557234,
        "GitHub · azahar-emu/azahar",
        "https://github.com/azahar-emu/azahar/releases/download/2127.1.1/azahar-android-vanilla-2127.1.1.apk",
        51235435, "c344402fd9e512fd2100676cfc758198d9391b418f49020d7ba2c74e64d74c83",
        "5ba2563e0d13fae2aba067d1c230cd1c863a93005c10d648ce5b331792aa0af1")
)

internal fun recommended(files: List<Pick>, installed: Set<String>): List<Emulator> {
    val systems = files.map { it.relative.substringBefore('/', "").lowercase() }.toSet()
    return catalog.filter { app -> app.systems.any { it in systems } && app.packages.none { it in installed } }
}

internal fun Emulator.checkIdentity(packageName: String, versionCode: Long, minSdk: Int, sdk: Int,
                                    certificates: List<String>) {
    check(id == packageName && code == versionCode) { "Unexpected package or version." }
    check(minSdk <= sdk) { "This release requires a newer Android version." }
    check(certificates == listOf(signer)) { "APK signing certificate mismatch." }
}
