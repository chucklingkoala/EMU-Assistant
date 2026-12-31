# EMU Assistant for Android

**0.1.0-dev11 · ARM64 · Android 10 or newer**

Copy games, with their titles and artwork, from a Windows EMU Assistant export to your handheld. The app shows the same [handheld screens](../shared/design/handheld.md) as the Windows app and works with the controller or by touch. It reads the NTFS drive directly through Android USB Host without root, never writes to it, and checks every copy with SHA-256. It can also install missing emulators.

[Set up once](#set-up-once) · [Manage games](#manage-games) · [Titles and artwork](#titles-and-artwork) · [Theme](#theme) · [Install emulators](#install-emulators) · [Test results](#odin-test-results) · [Read logs](#read-the-saved-test-log-over-usb) · [Build an APK](#build-a-debug-apk)

## Set up once

Do this **before you plug in the drive**. Android can't tell a memory card from a USB drive afterwards.

1. Set up ES-DE and let it create the system folders.
2. Open EMU Assistant and choose **Set up this device**, then **ROM folder**. Pick the same folder as in ES-DE, one level above `psp` and the others, such as `_EMU` on the SD card.
3. Choose **ES-DE folder** and pick ES-DE's own folder. It is usually called `ES-DE`, on the internal storage, and holds `gamelists` and `settings`.
4. If ES-DE keeps its artwork somewhere else, the app says so. Choose that folder under **Artwork folder**.

Everything here is also under **More → Where the games go**. The app remembers the folders. Without a ROM folder, games go to **Downloads/EMU Assistant**, without titles or artwork.

**Why isn't my SD card listed?** A card set up as internal storage has no folder of its own. Changing that erases the card, so back it up first. See [Android's SD card guide](https://support.google.com/android/answer/12153449).

## Manage games

1. Plug in the drive with a data cable. Decline any Android prompt to format or repair it.
2. Choose **Open the drive** and allow USB access. If Android is using the drive itself, **Take over the drive…** explains what that means and asks first. Interrupting a drive that is in use can damage its files.
3. Choose **Choose consoles and games**. **A** ticks a console, **X** opens its games. Games can be sorted by name, rating, play time, size or favourites.
4. Open **Manage games**. It shows what is copied, what is removed, what stays and whether it fits. **Details** lists every file. Nothing is written yet.
5. Choose **Copy to this device**. The screen stays on until the copy ends.
6. Choose **Close drive** before unplugging.

| Already on the device | What happens |
|---|---|
| A file with the same name and size | It stays. Missing titles and artwork are still added. |
| A file with the same name and another size | It stays, and **Details** shows both sizes. |
| Games in Downloads, without a ROM folder | Android can create another copy. |

**Stop…** keeps finished files and removes the unfinished one. The next copy goes on with the rest.

### Remove games

The ticks show what this device should have, so games that are already here are ticked when you open the drive. Untick a game or a console and open **Manage games** to remove it.

- **Manage games** says how many games go and how much space that frees. **Details** lists the files. Nothing is removed before you choose **Copy and remove** or **Remove from this device**.
- Games are removed first, so the space can be used for the new ones.
- Only files with the same name and size as on the drive are removed, with their artwork. The drive keeps everything.
- **Saves always stay**, such as `.srm`, `.sav` and save states next to a game. So do other versions of a game and games that aren't on the drive. Those are not ticked.
- Titles, favourites and play counts stay in ES-DE's gamelist for when the game comes back.
- **As it is here** in the list of consoles takes back all changes to the ticks.

Pressing **A** on a console with some of its games ticked first ticks all of them, then none, then the ones from before.

### What the app remembers

The app keeps a list of what it copied in its own storage on the handheld. Nothing is written to the drive.

- **copied before** marks a game that you had once and that is no longer here. The filter **Not copied yet** hides everything you had before, **On this device** shows only what is here.
- Ticked games that aren't copied yet come back the next time you open the drive. Games you unticked but didn't remove are ticked again.

What is here is looked up on the card each time the drive is opened, so games you copied or deleted some other way are noticed too. Each ROM folder has its own list. Clearing the app's data or uninstalling it removes them all.

Files of one game are ticked together: the same name with different extensions, and the files that a `.cue`, `.gdi` or `.m3u` names. Updates and DLC in folders such as `_Updates` are listed separately. **More → Folders of the drive** picks single files, also from a drive without an export.

## Titles and artwork

For the games you copy, or already have, the app brings over what ES-DE on the PC knows about them.

- **Game info** goes into ES-DE's `gamelists/<system>/gamelist.xml`. New games come with title, description, rating, favourite and play time. For games ES-DE on this device already lists, only missing descriptions are filled in. Your own titles, favourites and play counts stay.
- The previous gamelist is kept next to it as `gamelist.xml.bak`.
- The choice of a Windows emulator is left out, because it doesn't exist on Android.
- **Artwork** goes into `downloaded_media/<system>`: covers, screenshots, videos and whatever else was scraped, except PDF manuals. Files that are there already stay.

Close ES-DE before copying and start it again afterwards. Both can be turned off in **Manage games** or under **More**.

## Theme

ES-DE uses the same themes on Windows and Android. If the PC uses a theme this device lacks, the first screen offers **Get the theme of your PC**. It needs the [ES-DE folder](#set-up-once) and doesn't depend on the games you ticked.

1. In the Windows app, include ES-DE's settings and **Themes** when you copy to the drive.
2. Close ES-DE on this device, open the drive and choose **Get the theme of your PC**.
3. Start ES-DE and choose the theme under **UI Settings**. The app doesn't change ES-DE's settings.

The theme goes into `themes` in ES-DE's folder. Only the theme in use on the PC is copied, without its Git history. Linear is left out, because ES-DE for Android comes with it. If the device has another version of the theme in that folder, it stays, because old and new files don't work together. Delete that folder to get the one from the PC. **More → Theme of your PC** checks the theme again and adds missing files.

With Wi-Fi you can use the theme downloader in ES-DE instead. It keeps its themes in private storage, where this app can't see them, so the button is still offered.

## Install emulators

After you close the drive, the app offers the emulators that are missing for the games you copied. They are also under **More → Emulators**.

1. Choose an emulator, then **Download and install**, or **Only download** to install it later without a connection.
2. If Android opens **Install unknown apps**, allow EMU Assistant only if you trust it, then return. Confirm the installation in Android.
3. Set the emulator up. RetroArch needs a core for each console, and some need BIOS files.

**PSP games** need two more steps. Open PPSSPP and use **Browse** to allow the `psp` folder. In ES-DE, go to **Other settings → Alternative emulators** and choose **PPSSPP (Standalone)** for PSP. ES-DE's default is a RetroArch core, which shows a blank screen when it isn't installed. See the [ES-DE Android guide](https://docs.es-de.org/android/#ppsspp).

### Supported system folders

Suggestions use the first folder in each relative destination path. For example, `psp/Racing/game.iso` suggests PPSSPP. Selecting games from both `nes` and `snes` suggests RetroArch once. You can still import files from other systems and set up their emulators manually.

| System folder names | Official APK download | Offline filename |
|---|---|---|
| `psp` | [PPSSPP 2.0.2](https://www.ppsspp.org/files/2_0_2/ppsspp.apk) | `ppsspp.apk` |
| `nes`, `snes`, `gb`, `gbc`, `gba`, `megadrive`, `genesis`, `mastersystem`, `gamegear`, `psx`, `sfc`, `famicom`, `pcengine`, `atari2600`, `ngp`, `ngpc` | [RetroArch 1.22.2 ARM64](https://buildbot.libretro.com/stable/1.22.2/android/RetroArch_aarch64.apk) | `RetroArch_aarch64.apk` |
| `n3ds`, `3ds` | [Azahar 2127.1.1 vanilla](https://github.com/azahar-emu/azahar/releases/download/2127.1.1/azahar-android-vanilla-2127.1.1.apk) | `azahar-android-vanilla-2127.1.1.apk` |

### Prepare offline installers

**With Wi-Fi on the Odin**, choose **Only download** before going offline. Android can clear the app's private cache, so check that the list says **downloaded** before disconnecting.

**With a PC and the export drive**, download the exact APKs you need from the table. Create the `apks` folder alongside `manifest.json` on the USB drive and keep the filenames unchanged.

```text
EMUAssistant/
├── manifest.json
└── apks/
    ├── ppsspp.apk
    ├── RetroArch_aarch64.apk
    └── azahar-android-vanilla-2127.1.1.apk
```

In **Manage games**, tick **Look for … on the drive**. After the copy, the app checks only the missing emulators for those games. A missing or invalid APK leaves the copied games in place. Close the drive, then choose **Install** for each one. The app removes its cached copy after a successful installation.

The [catalog](app/src/main/java/com/chucklingkoala/emuassistant/EmulatorCatalog.kt) pins file size, SHA-256, package ID, version code and signing certificate. The app also checks Android compatibility and ARM64 libraries. New releases require a catalog update. The installer recognises PPSSPP Gold and standard RetroArch and leaves existing installations alone. Unmapped systems require manual setup.

## Odin test results

Tested on an AYN Odin Pro (`Odin_M2`, Android 10) with a portable 128 GB microSD card and a 4 TB NTFS drive in a UGREEN `0BDA:9201` enclosure.

**Dev10, copying**

| Check | Result |
|---|---|
| Take over the drive with the SD card mounted | 51 of 51 systems found |
| Two consoles in one copy, to the SD card | Hashes match the PC |
| PSP game, 1.67 GiB | 75 s with checking. Hash matches. Starts from PPSSPP and from ES-DE |
| RetroArch installer from the drive | Checked and installed |
| Screen during a copy longer than its timeout | Stays on, and turns off about 60 s after the copy |
| Stop during the second file | The first stays. No partial file is left |
| 139 GiB for a card with less free space | Shows what is missing. Nothing is written |

**Dev11, whole consoles with titles and artwork**

| Check | Result |
|---|---|
| Famicom, Super Famicom and N64 ticked as a whole | 1,114 files, 5.1 GB, copied and verified in 5 minutes |
| Titles | 1,088 entries added to ES-DE's gamelists |
| Artwork, first try | 1,501 of 10,509 files, then a USB read failed |
| Artwork again, without N64, after the fix below | 5,846 files, 5.6 GB, in 10 minutes without an error. Games that were there were skipped |
| A PSP game copied earlier | Got its missing details |
| Artwork for N64 | 3,185 files, 4.0 GB, in 6 minutes without an error |
| Theme of the PC, Cathode | 1,668 files, 454 MB, copied and checked in 2.5 minutes |
| Games already on the card | Recognised for all 7 consoles, in 4 seconds |
| 8 games of 4 consoles unticked and removed | 8 files and 23 artwork files, 1.7 GB, without an error. The other consoles were left alone |

The failed read was the app's fault. It asked Android for 64 KB of memory in one piece, which a long copy can leave it without. The app now reads in 16 KB pieces, resets the connection and tries again after a failure. The second run needed no reset, so that part is only covered by automated tests. Still to check on the Odin:

- [ ] ES-DE shows them after a restart, and its own favourites and play counts are unchanged
- [ ] a save next to a removed game stays
- [ ] the theme of the PC works in ES-DE
- [ ] a game with several discs
- [ ] a whole copy with Wi-Fi off
- [ ] a file beyond 2 TiB on the drive

## Read the saved test log over USB

Reconnect the Odin to the PC with USB debugging authorised. With the Odin as the only USB debugging device, run this from the repository root on Windows.

```powershell
.\android\read-probe.bat
```

The script prints the latest 100 lines. Use `android\read-probe.bat previous` for the previous log. The equivalent ADB command for the current log is

```sh
adb -d shell run-as com.chucklingkoala.emuassistant tail -n 100 no_backup/usb-probe.log
```

The debug app records UTC timestamps, device and USB details, retries, transfer sizes, verification hashes and errors. Logs are private to the app and excluded from backups. Once a log reaches 128 KiB, the next session rotates it. Logs survive restarts and in-place updates. Clearing app data or uninstalling removes them. If logging fails, use **More → Log → Copy the log**.

## Troubleshooting

| Message or symptom | What to check |
|---|---|
| No storage device | Check the data cable, enclosure and power. Try a powered hub if the drive disconnects during reads. |
| Taking over the drive is blocked | Android reports another active or uncertain secondary volume. Only the selected card observed mounted before USB attachment can be excluded from this check. |
| UAS only | The prototype requires SCSI Bulk-Only Transport. Try a compatible USB bridge. |
| Not enough space | Free up the amount shown or choose another destination. The app keeps 64 MiB free. |
| Stalled or incomplete read | The app resets the connection and tries again twice. If it still fails, check power and plug the drive in again. Your games stay ticked until all of them are here. |
| Unknown filesystem | The sector was readable but the signature was unrecognised. Check the partition format on Windows. |
| No consoles | Finish the copy to this drive on the PC. **More → Folders of the drive** still works. |
| No titles or artwork | Choose the ES-DE folder under **More → Where the games go**. Only games scraped on the PC have them. Restart ES-DE. |
| Theme not on this drive | Include **Themes** in the ES-DE section of the Windows app and copy to the drive again. |
| No emulator suggestion | Check the first folder in the relative path against the [supported folders](#supported-system-folders). An installed emulator or recognised alternative suppresses the suggestion. |
| Offline APK unavailable | Check the USB folder, filename and exact release. For a hash or certificate mismatch, discard the suspect APK and obtain a fresh copy from the listed publisher. |
| Install permission declined | Retry **Install** and review Android's permission for EMU Assistant. USB access and permission to install apps are separate. |
| RetroArch opens but the game fails to launch | Check that the core selected in ES-DE is installed in RetroArch and that any required BIOS files are available. |

The reader opens the first detected NTFS partition on LUN 0. It checks primary MBR entries or up to 16 GPT partitions with a maximum GPT table size of 256 KiB. It does not follow extended MBR chains. See the [NTFS reader](ntfs/README.md) for filesystem limits. Background copying, profiles, saves and emulator updates are future work.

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

- [app](app/) contains the screens, copying, titles and artwork, emulator catalog and APK installer.
- [usb-storage](usb-storage/) handles USB permissions, sector reads, partition detection and export metadata.
- [ntfs](ntfs/) contains the Rust reader and JNI adapter.
- [shared](../shared/) holds the [design of the handheld screens](../shared/design/handheld.md), data specifications and examples.

Set the app version in [app/build.gradle.kts](app/build.gradle.kts). Android tags use `android-v*`. Windows builds use the root Cargo project and `v*` tags.
