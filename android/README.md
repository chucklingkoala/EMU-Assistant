# EMU Assistant for Android

**0.1.0-dev10 · ARM64 · Android 10 or newer**

Copy games from a Windows EMU Assistant export to your handheld and install missing emulators from official downloads or APKs on the same USB drive. The app reads NTFS directly through Android USB Host without root. It leaves the USB source read-only and verifies each local copy with SHA-256. Android asks you to confirm each emulator installation.

[Install emulators](#install-emulators) · [ES-DE and PSP setup](#es-de-and-psp-setup) · [Choose a destination](#choose-a-destination) · [Import files](#try-the-usb-probe-on-the-odin) · [Test results](#odin-test-results) · [Read logs](#read-the-saved-test-log-over-usb) · [Build an APK](#build-a-debug-apk)

## First import on the Odin

1. Set up ES-DE and let it create the system folders. With USB storage disconnected, open **ES-DE setup → Choose ROM root** in EMU Assistant. Select the same parent folder as ES-DE, such as `_EMU` on the portable microSD card.
2. [Open the USB drive](#try-the-usb-probe-on-the-odin), choose one game and tap **Review**. For a PSP game, check that the destination is `_EMU/psp/<game>`. If you prepared [offline installers](#prepare-offline-installers), enable the USB installer check here.
3. Tap **Copy and verify**. Wait for verification and any APK checks to finish, then tap **Close drive**. Wait for the log to be saved before disconnecting.
4. Install any suggested emulator, open it and grant access to the game folder. Test the game directly before [launching it through ES-DE](#es-de-and-psp-setup).

## Install emulators

**Review** suggests missing emulators for the selected system folders. After copying the games, tap **Close drive**. When an emulator is missing, **Emulators** opens with suggestions first. You can also open it from the home screen before importing.

1. Tap **Install** and review the source, package, version and download size.
2. Choose **Download and install** or **Download only**. For a cached APK use **Verify and install**.
3. If Android opens **Install unknown apps**, allow EMU Assistant only if you trust it, then return. Confirm each installation in Android. You can revoke install access in Android settings afterwards.
4. Tap **Open** to configure the installed emulator. Choose the matching standalone emulator or RetroArch core in ES-DE. Cores and BIOS files require separate setup.

### Supported system folders

Suggestions use the first folder in each relative destination path. For example, `psp/Racing/game.iso` suggests PPSSPP. Selecting games from both `nes` and `snes` suggests RetroArch once. You can still import files from other systems and set up their emulators manually.

| System folder names | Official APK download | Offline filename |
|---|---|---|
| `psp` | [PPSSPP 2.0.2](https://www.ppsspp.org/files/2_0_2/ppsspp.apk) | `ppsspp.apk` |
| `nes`, `snes`, `gb`, `gbc`, `gba`, `megadrive`, `genesis`, `mastersystem`, `gamegear`, `psx`, `sfc`, `famicom`, `pcengine`, `atari2600`, `ngp`, `ngpc` | [RetroArch 1.22.2 ARM64](https://buildbot.libretro.com/stable/1.22.2/android/RetroArch_aarch64.apk) | `RetroArch_aarch64.apk` |
| `n3ds`, `3ds` | [Azahar 2127.1.1 vanilla](https://github.com/azahar-emu/azahar/releases/download/2127.1.1/azahar-android-vanilla-2127.1.1.apk) | `azahar-android-vanilla-2127.1.1.apk` |

### Prepare offline installers

**With Wi-Fi on the Odin**, open **Emulators → Install → Download only** before going offline. Android can reclaim the app's private cache, so check for **Offline APK** before disconnecting.

**With a PC and the export drive**, download the exact APKs you need from the table. Create the `apks` folder alongside `manifest.json` on the USB drive and keep the filenames unchanged.

```text
EMUAssistant/
├── manifest.json
└── apks/
    ├── ppsspp.apk
    ├── RetroArch_aarch64.apk
    └── azahar-android-vanilla-2127.1.1.apk
```

During **Review**, tick **Check EMUAssistant/apks on USB for offline installers**. After the batch finishes, the app checks only the missing emulators suggested for those games. A missing or invalid APK leaves verified games in place. Tap **Close drive**, then **Install → Verify and install** for each cached APK. The app removes its cached copy after a successful installation.

The [catalog](app/src/main/java/com/chucklingkoala/emuassistant/EmulatorCatalog.kt) pins file size, SHA-256, package ID, version code and signing certificate. The app also checks Android compatibility and ARM64 libraries. New releases require a catalog update. The installer recognises PPSSPP Gold and standard RetroArch and leaves existing installations alone. Unmapped systems require manual setup.

## ES-DE and PSP setup

1. In ES-DE for Android, choose your ROM directory and generate the system folders. The test Odin uses `_EMU` on a portable exFAT microSD card and keeps ES-DE application data on internal storage.
2. Before connecting USB storage, open **ES-DE setup** in EMU Assistant. Check the detected ES-DE and PPSSPP versions. Use **Install PPSSPP** if missing. ES-DE itself is obtained separately from its publisher.
3. Tap **Choose ROM root** and approve the same directory you chose in ES-DE. On the test Odin this is `_EMU`, one level above `psp`. Android grants each app its own access. **Choose media** optionally remembers a separate artwork folder for future use. This build copies game files only.
4. Tap **Back to drives** and follow the [USB instructions](#try-the-usb-probe-on-the-odin). If the export manifest includes the `psp` system, tap **PSP** to open it directly. Pick a single PSP ISO or CSO. Check that **Review** shows `psp/<game>` under the chosen root.
5. After verification, close the drive and disconnect it. Return to **ES-DE setup** and tap **Recheck**. The scan counts ISO, CSO, CHD and PBP files below `psp`. It does not establish that an image is playable.
6. Open PPSSPP, complete its first-run prompts and use **Browse** to grant access to the `psp` folder. Launch the game once directly. In ES-DE, go to **Other settings → Alternative emulators** and choose **PPSSPP (Standalone)** for PSP. Rescan or restart ES-DE, launch the same game and check that a save survives a restart. See the [ES-DE Android guide](https://docs.es-de.org/android/#ppsspp).

## Choose a destination

Open EMU Assistant **before connecting the USB drive**. Check **Save to** on the home screen. The app remembers selected folders across restarts. Use **Reset** to release a saved grant. If Android revokes access or you replace the card, select the folder again.

| Destination | How to select it | What happens on a repeat import |
|---|---|---|
| Default Downloads | Leave **Downloads/EMU Assistant** selected or tap **Reset**. | Android can create another copy. |
| Custom local folder | Tap **Choose folder** and select a subfolder in Downloads or internal storage. | The batch stops if the destination name already exists. |
| Portable microSD | Insert the card before opening the app. Tap **Choose folder** and select a folder on the card before attaching USB storage. | The same custom folder rules apply. |

**Why isn't my SD card listed?** Android can use a microSD card as portable storage or adopt it as private internal storage. An adopted card has no separate portable destination in the picker. The test Odin originally used an adopted card and now exposes its 128 GB SanDisk card as portable storage.

The app reports when no portable card is visible and leaves the card's storage mode untouched. **Formatting a card erases its data.** Back up its contents before considering a change of storage mode. See [Android's SD card guide](https://support.google.com/android/answer/12153449).

## Try the USB probe on the Odin

1. Install the [debug APK](#build-a-debug-apk), open the app and choose a destination with enough free space. Start with an empty folder.
2. Connect the drive with a USB data cable. Decline any Android prompt to format or repair the drive. Close other apps using it.
3. Tap **Refresh devices** if necessary, then **Open drive** and approve USB access.
4. If **Interface busy** appears, use **Try exclusive access** only when the drive is unmounted and idle. This can disconnect Android's storage driver. Interrupting a mounted drive risks data loss. If unsure, cancel.
5. Tap **Consoles** to browse systems from a complete format-1 export at `EMUAssistant/manifest.json`. You can also browse folders manually. Tick files across as many folders as needed. For multi-file games, select every required track, disc and playlist.
6. Tap **Review** to check the destination, relative paths, total size and free space. **Copy and verify** is unavailable if the batch does not fit. Tap it and keep the app in the foreground. The screen stays on while copying, but the power button still turns it off. Progress, speed and estimated time include copying and reading the saved files back.
7. Tap **Close drive**. Wait for **Read complete** or **Stopped** and **Log saved on device** before unplugging. Open the saved game in your emulator and grant it access to the local folder if prompted.

The app preserves paths relative to the export's ROM root. Files outside that root keep their drive-relative paths. Each file becomes visible under its final name after the incoming stream and destination hashes match. **Cancel copy** keeps verified files and attempts to remove the current temporary file. Transfers cannot resume partway through a file.

## Odin test results

Tested on an AYN Odin Pro (`Odin_M2`, Android 10) with a 4 TB NTFS drive in a UGREEN `0BDA:9201` enclosure. The normal USB claim was busy. A confirmed exclusive retry opened the Bulk-Only interface. The probe verified both GPT checksums and found one NTFS partition.

Dev6 mapped **51 of 51 systems** and completed two separate single-file imports to default Downloads. Times include SHA-256 readback.

| File size | Exact bytes | Elapsed | Result |
|---|---:|---:|---|
| 4.22 GiB | 4,528,902,731 | 121.1 s | Verified |
| 1.32 GiB | 1,412,169,728 | 39.2 s | Verified |

Dev7 passed the automated folder selection tests, including the Downloads identifier returned by the Odin. A physical copy through that picker still needs confirmation.

Dev8 detected ES-DE 3.5.0-65 and PPSSPP v2.0.2. A cold restart confirmed that the app retained access to the same microSD ROM root as ES-DE.

Dev9 downloaded and verified Azahar vanilla from GitHub and RetroArch ARM64 from Libretro on the Odin. After Android confirmation, the app detected both installed packages. It recognised the existing PPSSPP installation without replacing it.

**Still to verify on the Odin** are a multi-file batch, writing games to the portable card, staging APKs from USB and launching a copied PSP game through ES-DE. The 51 systems above refer to export browsing. Emulator suggestions cover the [19 folder names](#supported-system-folders) listed above.

## Dev10 test checklist

| Check | Expected result |
|---|---|
| Select two mapped systems sharing RetroArch | Review suggests RetroArch once if neither recognised package is installed. |
| Import a game with Wi-Fi off, a missing emulator, an empty APK cache and the matching USB installer | The log reports a verified offline APK. After closing the drive, **Verify and install** opens Android's installer. |
| Use Download only, then retry without Wi-Fi | The app verifies the cached APK again before installation. |
| Cancel installation or deny permission | No app is replaced. A later retry remains available. |
| Provide a modified offline APK | Verification fails and the installer never opens for that file. |
| Choose the ROM root, close the app and reopen it without USB attached | The same folder is selected, the installed versions appear and the PSP scan completes. |
| Import a PSP image and unplug USB | The file appears under `psp`, opens in PPSSPP and launches through ES-DE with the standalone emulator selected. |
| Choose an empty Downloads subfolder through the system picker | **Save to** shows the selected folder. A small file copies there and opens after disconnecting. |
| Select a small game from each of two consoles in one batch | **Review** shows both paths and the combined size. The log contains two verified digests and a single batch completion time. |
| Repeat in a portable microSD folder | Files appear in the selected tree. A repeat import stops without replacing the existing file. |
| Copy for longer than the screen timeout without touching the device | The screen stays on until the batch ends, then times out normally. |
| Select more than the portable card can hold | **Review** shows the shortfall and **Copy and verify** is unavailable. Nothing is written. |
| Cancel during the second file | The first file remains verified. The second stays selected and no partial file appears under its final name. |
| Compare with Windows | Run `Get-FileHash -Algorithm SHA256` on the original file and compare the digest with the logged value. |

The automated large-stream test copies and verifies 4 GiB plus 17 bytes in bounded memory. The physical 4.22 GiB transfer separately confirms large-file support on the tested destination. Access to a specific disk location beyond 2 TiB still needs a hardware check.

## Read the saved test log over USB

Reconnect the Odin to the PC with USB debugging authorised. With the Odin as the only USB debugging device, run this from the repository root on Windows.

```powershell
.\android\read-probe.bat
```

The script prints the latest 100 lines. Use `android\read-probe.bat previous` for the previous log. The equivalent ADB command for the current log is

```sh
adb -d shell run-as com.chucklingkoala.emuassistant tail -n 100 no_backup/usb-probe.log
```

The debug app records UTC timestamps, device and USB details, retries, transfer sizes, verification hashes and errors. Logs are private to the app and excluded from backups. Once a log reaches 128 KiB, the next session rotates it. Logs survive restarts and in-place updates. Clearing app data or uninstalling removes them. If logging fails, use **Copy report**.

## Troubleshooting

| Message or symptom | What to check |
|---|---|
| No storage device | Check the data cable, enclosure and power. Try a powered hub if the drive disconnects during reads. |
| Exclusive retry blocked | Android reports another active or uncertain secondary volume. Only the selected card observed mounted before USB attachment can be excluded from this check. |
| UAS only | The prototype requires SCSI Bulk-Only Transport. Try a compatible USB bridge. |
| Not enough space | Free up the amount shown or choose another destination. The app keeps 64 MiB free. |
| Stalled or incomplete read | Save the report, check power and reconnect. The app does not reset the device. |
| Unknown filesystem | The sector was readable but the signature was unrecognised. Check the partition format on Windows. |
| No console list | Check that the export completed and contains a supported manifest. Manual browsing remains available. |
| No emulator suggestion | Check the first folder in the relative path against the [supported folders](#supported-system-folders). An installed emulator or recognised alternative suppresses the suggestion. |
| Offline APK unavailable | Check the USB folder, filename and exact release. For a hash or certificate mismatch, discard the suspect APK and obtain a fresh copy from the listed publisher. |
| Install permission declined | Retry **Install** and review Android's permission for EMU Assistant. USB access and permission to install apps are separate. |
| RetroArch opens but the game fails to launch | Check that the core selected in ES-DE is installed in RetroArch and that any required BIOS files are available. |

The reader opens the first detected NTFS partition on LUN 0. It checks primary MBR entries or up to 16 GPT partitions with a maximum GPT table size of 256 KiB. It does not follow extended MBR chains. See the [NTFS reader](ntfs/README.md) for filesystem limits. Background copying, automatic game grouping and emulator updates are future work.

## Build a debug APK

Use JDK 17, Android SDK Platform 35, an Android NDK and Rust with Cargo. The [Gradle configuration](usb-storage/build.gradle.kts) supports Windows and Linux x86-64 build hosts. Set `ANDROID_NDK_HOME` to the NDK directory (r27c tested on Windows) and configure the SDK through Android Studio or `ANDROID_HOME`.

From the `android` directory in PowerShell, add the Rust target once and build the APK.

```powershell
rustup target add aarch64-linux-android
.\gradlew.bat testDebugUnitTest :app:assembleDebug
```

On Linux, use `bash gradlew testDebugUnitTest :app:assembleDebug` after adding the Rust target. Gradle builds the ARM64 library with Cargo. Run the [Rust and sample disk tests](ntfs/README.md#tests) separately.

The APK is written to `app/build/outputs/apk/debug/app-debug.apk`. The [Android workflow](../.github/workflows/android.yml) produces a debug artifact. Use the same signing key for in-place updates.

### Offline Windows builds

From the repository root, run `android\build-offline.bat` to run the JVM tests and assemble the APK using the project-local cache. The script expects the SDK in `android/.gradle/sdk`, the Gradle cache in `android/.gradle/user-home` and the Android user directory in `android/.gradle/user`. These paths are ignored by Git. Preserve the debug signing key. A fresh checkout or a new dependency may require an online build first.

## Modules

- [app](app/) contains the Compose browser, batch transfers, ES-DE setup, emulator catalog and APK installer.
- [usb-storage](usb-storage/) handles USB permissions, sector reads, partition detection and export metadata.
- [ntfs](ntfs/) contains the Rust reader and JNI adapter.
- [shared](../shared/) holds cross-platform data specifications and examples.

Set the app version in [app/build.gradle.kts](app/build.gradle.kts). Android tags use `android-v*`. Windows builds use the root Cargo project and `v*` tags.
