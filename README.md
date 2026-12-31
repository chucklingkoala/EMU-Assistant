<p align="center">
  <img src="Icon/EMU%20Assistant.png" alt="EMU Assistant" width="160">
</p>

<h1 align="center">EMU Assistant</h1>

<p align="center">
  <a href="https://github.com/chucklingkoala/EMU-Assistant/actions/workflows/build.yml"><img src="https://github.com/chucklingkoala/EMU-Assistant/actions/workflows/build.yml/badge.svg" alt="Build"></a>
  <a href="https://github.com/chucklingkoala/EMU-Assistant/releases/latest"><img src="https://img.shields.io/github/v/release/chucklingkoala/EMU-Assistant" alt="Latest release"></a>
</p>

<p align="center">
  Pack up your <a href="https://es-de.org">ES-DE</a> setup and take it with you.<br>
  Pick the consoles you want, copy them to an external drive, then deploy them on a handheld or second PC: ROMs, emulators, BIOS, scraped media, ES-DE and all.<br>
  Saves made on the handheld come back the same way. It also keeps ES-DE, RetroArch and your emulators up to date, with a backup of every update.
</p>

<p align="center">
  <img src="docs/images/export.png" alt="EMU Assistant export screen" width="900"><br>
  <img src="docs/images/handheld.png" alt="The handheld screen, for a controller" width="900">
</p>

---

## What it does

Say your main emulation box has terabytes of games, and your handheld (a ROG Ally, Legion Go, Steam Deck running Windows…) has room for only some of them. EMU Assistant moves that subset for you:

1. **Export:** on the main machine, tick the consoles you want. EMU Assistant works out which emulators those consoles use and copies everything to an external drive. This covers the ROMs, the emulators (with their BIOS files, configs and saves), the scraped media, the gamelists and ES-DE itself. Folder paths stay the same.
2. **Deploy:** plug the drive into the handheld and run `EMUAssistant.exe` from the drive. It copies everything into place and points ES-DE at the new ROM folder.
3. **Bring back:** saves and save states made on the handheld travel back to the main machine over the same drive, with a backup of every save they replace.
4. **Direct play (optional):** run ES-DE and the emulators straight from the drive, on any Windows PC and under any drive letter. The drive keeps working for Export and Deploy, and turning it off puts the drive back as it was.
5. **Update:** check for newer builds of ES-DE, RetroArch (and its cores) and your portable emulators, and install the ones you tick. Every file an update replaces is saved in a zip first, so you can roll it back.

Copies are **incremental and resumable**. Files that are already up to date are skipped, and an interrupted copy picks up where it stopped. **Newer files at the destination are never overwritten**, so save games made on the handheld are safe until you bring them back.

## Features

- **Console picker** listing every ES-DE system that has games, with file count, ROM size, media size and the total space each one needs.
- **Pick single games** of a system, e.g. only the Switch games you're playing right now. Their updates and DLC from `_Updates` come along automatically. Titles, ratings and play times from your gamelists help you choose.
- **Fill the drive by rules:** your favourites, what you played lately, then the best rated games, up to the space you give. Keep the rules and every export follows your ES-DE favourites.
- **Handheld screen:** the whole app for a controller or a thumb. Choose consoles and games, see what fits, copy them, and send your saves back, without a mouse.
- **Profiles** for several devices: one selection for the ROG Ally, another for the Legion Go, on one shared drive or a drive each. Deploy on each device ticks its own part.
- **Bring saves back** from the handheld to the main machine: saves and save states are found in the emulator folders and ticked for you, and every save they replace is kept in a backup zip.
- **Direct play from the drive:** on a fast external SSD, start ES-DE right from the drive on any Windows PC. A report shows what's ready, what will be fixed and which emulators are missing or keep their settings on each PC; missing emulators and RetroArch cores can be downloaded. Other PCs can add their ROMs, custom consoles, and emulators the drive lacks, to the same drive. Fully reversible.
- **Automatic emulator detection** using ES-DE's own `es_systems.xml` and `es_find_rules.xml`. It respects the alternative emulators you picked in ES-DE, for a whole system or for individual games.
- **Slot in any other emulator:** Export also lists the rest of your `Emulators` folder and shows which ones the drive doesn't have. Tick the ones to add, including emulators ES-DE ships no rules for, and the drive's ES-DE is set up to start them.
- **Fuel-can gauge** showing how full the destination drive will be after the sync, and a warning before you run out of space.
- **Mirrored paths:** `D:\Games\ROMs\snes` on the main box becomes `E:\Games\ROMs\snes` on the drive.
- **Relocatable deploy:** put ES-DE on `C:` and the ROMs on an SD card if you like. `es_settings.xml` is updated to match.
- **Safe syncing:**
  - Files are skipped when size and modified time already match.
  - Copies are written atomically, so an interrupted run never leaves a half-written file under its real name.
  - Newer files at the destination are kept, and an optional verify pass re-reads each copy.
  - Small files (scraped media, configs) are copied four at a time, which is several times faster on drives with tens of thousands of them.
- **Skip the bulk you don't need:** RetroArch's cheat database and its menu thumbnails can be left out. Both can be downloaded again from RetroArch's online updater.
- **Mirror mode (optional):** deletes ROMs and media at the destination that you've removed at the source. It always asks first.
- **Program updates:** finds the newest release of ES-DE, RetroArch and the portable emulators you have installed, and updates only the ones you tick. RetroArch cores can be updated too. Settings and saves are never overwritten, and a backup zip lets you undo an update, completely or file by file.
- **Settings (⚙):** preferences that don't change from run to run live behind the cog in the top right corner and are remembered.
- **Keeps itself up to date:** tells you when a new EMU Assistant is out and updates itself with one click. The download is checked against the SHA-256 checksum published with the release.
- **Scheduled syncs:** `EMUAssistant.exe --export` copies the saved selection without opening the window (see [Tips & troubleshooting](#tips--troubleshooting)).
- **A single small `.exe`** with no installer and no runtime. It remembers your last selection.

## Android companion

The [Android companion](android/README.md) is a prototype for browsing an NTFS USB drive and importing selected files in batches on the AYN Odin Pro. The instructions below cover the Windows application.

## Requirements

- Windows 10 or 11 on both machines.
- The **portable** release of ES-DE (the folder containing `ES-DE.exe`, with `Emulators\` next to it). The ROM folder can live anywhere: inside the ES-DE folder, or somewhere separate such as `D:\Games\ROMs`.
- An external drive large enough for your selection. NTFS is recommended. exFAT works for copying, but ES-DE itself runs slowly from exFAT (see the ES-DE user guide). FAT32 can't hold files of 4 GB or more; EMU Assistant warns before copying.

## Getting started

Download `EMUAssistant.exe` from the [latest release](https://github.com/chucklingkoala/EMU-Assistant/releases/latest) (or [build it yourself](#building-from-source)) and run it on your main emulation machine. It needs no installation.

> Put `EMUAssistant.exe` in your ES-DE folder (next to `ES-DE.exe`) and it finds your setup automatically. Otherwise, click **Browse…** and pick the ES-DE folder.

### 1. Export to the drive (main machine)

<img src="docs/images/export.png" alt="Export screen after Analyze" width="900">

1. **ES-DE folder:** pick the folder that contains `ES-DE.exe`, then press **Scan**. Your ROM and media folders are read from ES-DE's settings, so a custom ROM path is picked up automatically.
   Feeding more than one device? See [Profiles](#profiles-one-selection-per-device).
2. **Destination:** pick the external drive with **Drives…**, or browse to a folder.
3. **Tick the consoles** you want. The **Total** column shows how much space each one needs, and the emulators they use appear on the right. To take only some games of a console, click its **Games** button (see [Choosing games](#choosing-games)).
4. Press **Analyze**. EMU Assistant compares your setup with the drive:
   - The **To copy** column shows what's missing or changed; *up to date* means nothing needs copying.
   - The status bar shows the totals: files to copy, files already up to date, and newer files at the destination that will be kept.
   - The fuel can shows exactly how full the drive will be.
5. Press **Copy to drive**. You can **Cancel** at any time and run it again later; it continues where it left off.

When the copy finishes, the drive contains:

```
E:\
├── EMUAssistant.exe           ← the app, ready for the other machine
├── EMUAssistant\manifest.json ← what was exported, and from where
├── Emulation\ES-DE\...        ← ES-DE, Emulators\, gamelists, media (same paths as the source)
└── Games\ROMs\...             ← only the consoles you selected
```

#### Choosing games

Click the **Games** button of a system (it shows `50 games`) to open the game picker. Tick the games you want, then press **Done**. The button then shows `12 / 50 games`, and the sizes and the fuel can follow your picks. Your picks are remembered.

- **Updates and DLC come with their game.** Files in a folder such as `_Updates`, `_DLC` or `Updates` are matched to their game by title ID (Switch, Switch 2) or serial (PlayStation, e.g. `CUSA00001-UPDATE`). Files without an ID are matched by name, so `Super Mario Bros Wonder v1.1.0.nsp` goes with `Super Mario Bros. Wonder.nsp`. Hover over *+ 3 updates/DLC* to see which files were matched. A file that matches no game is listed as a game of its own.
- **Shared folders are always copied.** Other folders starting with `_`, such as `_Firmware` and `_Keys`, go with every selection.
- **One game, all its files.** A game folder (PS3, Wii U, PS4), a `.cue` sheet with its tracks, or an `.m3u` playlist with its discs counts as one game.
- **Scraped media** is copied for the picked games only. The gamelist is copied whole.
- **Unticked games stay on the drive.** Unticking a game only stops it being copied. Games already on the drive are kept, even with *Delete files missing from source* on. To make room, see [Removing games from the drive](#removing-games-from-the-drive).
- **Select all** in the picker goes back to copying every game, including games you add later.

<img src="docs/images/games.png" alt="Game picker with a few SNES games ticked" width="900">

The list shows the titles from your gamelists, with the size, rating, when you last played and for how long. Click a column's name to sort by it (★ puts your favourites first). Above the list you can narrow it down to favourites, games you (never) played, a genre, one of your ES-DE collections, a number of players or a rating; **Select all** and **Select none** then only touch the games you see. Games you haven't scraped are listed by file name.

The picker also works in **Deploy** mode, where it lists the games on the drive, so you can put only some of them on the handheld.

Exporting again later only copies what changed. Selecting more consoles adds them to the same drive. Drives exported with an older version (which used `EMU Assistant\` and `EMU Assistant.exe`) are still recognized and are switched to the new names on the next export.

#### Filling the drive by rules

Press **Fill…** above the consoles to have games chosen for you:

<img src="docs/images/fill.png" alt="Fill window with the rules and the games they give per console" width="900">

- **Space to use:** suggested from the free space on the drive plus what this PC already has there, leaving 5% free. It covers everything that is selected, so also media, emulators and ES-DE.
- **Always take:** your favourites, games played in the last so many days, and the games in custom collections you tick.
- **Then fill with** the best rated games, the ones you played most or last, or the smallest, at most so many per console if you like.
- **Leave out** completed games, hidden games or games over a size. Favourites and games in a ticked collection come along anyway.
- **Consoles:** all of them, or only the ones ticked now.

The window shows right away how many games that gives per console; hover over a console for their names. **Choose these games** ticks them, and you can change the ticks afterwards. The information comes from ES-DE's gamelists, so scrape your games first: without ratings there is nothing to order by.

Tick **Choose again at every scan and export** to keep the rules, in the active profile if there is one. Mark a game as favourite in ES-DE, and the next export (also with `--export`) takes it along. Ticking a console or game by hand ends the rules, because the next scan would undo your change.

#### Removing games from the drive

Games that are on the drive but no longer selected take up space. After **Analyze**, EMU Assistant says how many there are. **Remove from drive…** lists the games and their files first, and deletes them, with their media, after you confirm. Your PC keeps them. Only files that are the same as the ones on this PC are deleted, games that another profile on the drive uses stay, and so do games that only other PCs have. `--export` never deletes anything.

#### Adding other emulators

The emulators your ticked consoles use go along by themselves. Below them, **Not used by the ticked consoles** lists everything else in your ES-DE folder's `Emulators` folder, and says which ones are *not on the drive*. Nothing there is ticked for you; tick an emulator to take its whole folder along. The ticks are remembered, per profile.

On a [Direct play](#4-direct-play-run-es-de-straight-from-the-drive) drive that another PC set up, the list shows only the emulators the drive lacks. An emulator that is already on the drive, with its settings and saves, is never touched.

ES-DE starts an emulator only when it knows where to find it and which command to use. When you add one that ES-DE ships no rules for (such as Eglantine), EMU Assistant adds **your own** custom find rule and launch command for it to the ES-DE on the drive. It is added after the drive's other choices for that console, so the default stays; pick it in ES-DE under **Other settings > Alternative emulators**. Entries already on the drive aren't changed, and a file that is changed is first kept as `.emuasist-bak`.

- *on the drive, but its ES-DE doesn't know it*: you copied the folder there by hand. Press **Register** to add the rule and command.
- *no launch command*: ES-DE on this PC can't start it either. It can be copied, but see [Tips & troubleshooting](#tips--troubleshooting) to teach ES-DE about it.
- *not completely copied yet*: an earlier copy was interrupted. Tick it again to finish.

An added emulator brings the settings and saves inside its folder. Deploy lists it like the other emulators on the drive; tick it there to copy it on.

#### Profiles: one selection per device

A profile remembers a selection under a name: the ticked consoles, picked games, emulator choices, the ES-DE parts, the media and gamelist switches, and the destination. Use the **Profile** row above the ES-DE folder:

- **New…** saves what is on screen under a name, e.g. `ROG Ally`. From then on, changes you make are kept in that profile.
- Pick another profile in the list to switch: its consoles, games and destination come back. **(none)** leaves the current selection as it is without a profile.
- **Rename…** and **Delete** act on the profile in the list. Deleting forgets the profile; the selection on screen stays.

Profiles work with one drive for all devices and with a drive per device. When you export under a profile, the drive records that profile's selection. Deploy then offers a **Profile** choice: pick `ROG Ally` and only the Ally's consoles, games and emulators are ticked. The handheld remembers its profile for next time. **Everything on the drive** ticks everything, as before.

With two profiles on one drive, a console's size shown in Deploy before Analyze is the one from the last export of that console; Analyze is exact.

### 2. Deploy from the drive (handheld / second PC)

<img src="docs/images/deploy.png" alt="Deploy screen" width="900">

1. Plug in the drive and run **`EMUAssistant.exe` from the drive**. It opens in **Deploy** mode with the package already loaded.
2. Check the **target folders**. They default to the same paths as on the main machine, but each one can be changed. For example, ROMs can go to an SD card while ES-DE stays on `C:`. Changing the ES-DE folder moves the ROM and media folders with it if they were inside it.
3. Untick any consoles you don't want on this machine.
4. Press **Analyze**, then **Deploy to this machine**.

If the ROM or media folder ends up somewhere different from the main machine, EMU Assistant updates `ROMDirectory` and `MediaDirectory` in the target's `es_settings.xml`. The original is kept as `es_settings.xml.emuasist-bak`. Start ES-DE and play.

The target folders you chose and the consoles, games and emulators you ticked are remembered on this machine, so the next deploy from the same main machine starts with them. Consoles that are new on the drive since then are ticked too.

If the drive was exported under [profiles](#profiles-one-selection-per-device), pick this device's profile in the **Profile** row first.

#### The handheld screen

The handheld screen does what the normal window does, full screen and with a controller, a thumb, or the arrow keys. The first screen shows the space on the drive or device, what your choice adds to it and what is free after that, and has three large buttons:

- **Get games** deploys what you chose. It tells you how many games are new, whether they fit, and which saves on the device would be replaced. You can then copy everything, or keep the saves on this device.
- **Choose consoles and games** lists the consoles with their size and whether they are here already. **X** opens the games of a console: tick them one by one, or filter by rating, players, genre or collection and tick all that is listed. The space bar below the list follows every tick.
- **Send my saves** copies new and newer saves to the drive, like [Bring back](#3-bring-saves-back-handheld-to-main-machine). Bring them home on the main machine.

<p>
  <img src="docs/images/handheld-consoles.png" alt="Consoles on the handheld screen, with the space bar below" width="445">
  <img src="docs/images/handheld-games.png" alt="Choosing the games of a console with a controller" width="445">
</p>

On the main machine the same screen works the other way: **Copy games to the drive**, **Choose consoles and games**, and **Bring saves home**. There you can also fill the drive by rules, choose another drive, and remove games from it that you no longer choose.

**More…** has the rest: options and emulators, profiles, where the games go, updates of ES-DE and the emulators, backups, direct play, settings and the log. A new device can be set up here too: pick the drive its games go to. For typing you still need the normal window: folders, searching games by name, naming a profile, and the update sources.

| Controller | Keyboard | Does |
|---|---|---|
| D-pad or left stick | Arrow keys | Move; left and right change a value, or go to the next letter in a list of games |
| **A** | Enter | Select |
| **B** | Esc | Back |
| **X** | X | Games of a console, details, or the buttons above a list |
| **LB** / **RB** | Page Up / Page Down | A page up or down |
| **Y** | | To the normal window, and back |

With a controller connected, **Y** opens the handheld screen from any tab of the normal window, on any PC, and **Y** again returns to that tab. **🎮 Handheld screen** at the top does the same.

It opens by itself when EMU Assistant is started from a drive that was deployed on this device before, and the device has a screen of up to 10 inches, or a touch screen and a gamepad. Change that under **⚙ Settings > General**, or start it with `EMUAssistant.exe --handheld`, for example from a Steam shortcut. Gamepads are read as Xbox controllers (XInput); start EMU Assistant through Steam to use another kind.

### 3. Bring saves back (handheld to main machine)

Deploy never overwrites a newer file, so saves made on the handheld stay there. The **Bring back** tab carries them home in two hops over the same drive:

1. **On the handheld:** run `EMUAssistant.exe` from the drive, open **Bring back**, and press **Find changes**. The direction is *this machine to the drive*. Press **Bring back** to copy the ticked files to the drive.
2. **On the main machine:** plug in the drive, open **Bring back** (the direction is now *the drive to this machine*), press **Find changes**, then **Bring back**.

What is listed and what is ticked:

- Only the **emulator folders** are compared: files that are new or newer on the side they come from. ES-DE, its settings, the ROMs and the gamelists never travel back.
- **Saves** are ticked for you: save folders such as `saves`, `states`, `memcards`, `savedata`, Dolphin's `GC` and `Wii`, and save files such as `.srm`, `.sav`, `.mcd`, `.gci`.
- **Settings** (`.ini`, `.cfg`, `.yml`, …) and **other files** are listed unticked, grouped per emulator, so you can pick them. A handheld's settings usually don't belong on the main machine.
- Caches, shaders, logs, RetroArch's cheats and thumbnails are left out.
- Emulators that are running are skipped; close them and press **Bring back** again.

On the main machine, every save that is about to be replaced is first put in a backup zip in the same backups folder the updates use (one zip per emulator, the last 3 per emulator kept). To undo, press **Restore…** in the Bring back tab and tick the backup, or expand it and tick single saves.

### 4. Direct play: run ES-DE straight from the drive

<img src="docs/images/direct-play.png" alt="Direct play window with the drive's report before enabling" width="900">

An export drive normally only carries your setup to another machine. With **Direct play** on, the same drive also *runs* it: plug it into any Windows PC, start ES-DE from the drive, and it finds its ROMs and emulators there, whatever drive letter it gets. Use a fast external SSD formatted as NTFS; ES-DE is slow from exFAT and from spinning disks.

The drive stays a normal export drive. **Export** to it, **Deploy** from it (with profiles and picked games) and **Bring back** all work exactly as before, also while Direct play is on.

**Turning it on**

1. Export as usual, with **ES-DE application** and **ES-DE settings** ticked in the ES-DE section, so ES-DE itself is on the drive.
2. Run `EMUAssistant.exe` from the drive. In the **Deploy** tab, press **Direct play…**. EMU Assistant checks the drive and shows a report (nothing is changed yet):
   - **General:** whether ES-DE runs in portable mode and finds the ROM and media folders under any drive letter. A note appears when the drive isn't NTFS.
   - **Emulators,** for every emulator the consoles on the drive use:
     - *ready*: on the drive, and ES-DE finds it there.
     - *will be registered with ES-DE*: on the drive, but outside the ES-DE folder, so ES-DE wouldn't look there. Enable fixes that.
     - *not on this drive*: it wasn't exported (often because it's installed under `Program Files`). Tick **download** to fetch it, when EMU Assistant knows where its releases come from (see [Where updates come from](#where-updates-come-from)).
     - *switch to portable mode*: the emulator keeps its settings in your Windows user profile on each PC. Tick it to keep them on the drive instead. They start out empty there; settings and BIOS files from the PC's user profile aren't copied.
     - *portable mode unknown*: EMU Assistant doesn't know how this emulator stores its settings.
   - **RetroArch cores** that the consoles need but that aren't in RetroArch's `cores` folder; tick to download them.
   - **Emulator settings** that still name folders of the main machine. RetroArch's are fixed for you; for other emulators, change them in the emulator while it runs from the drive.
3. Press **Enable direct play** (or **Download … selected and enable** when you ticked downloads).
4. Press **Start ES-DE**. You can also start `ES-DE.exe` on the drive directly, or make a shortcut to `EMUAssistant.exe --play` (see below).

<img src="docs/images/direct-play-on.png" alt="Direct play on, with the list of files it changed" width="900">

**What Enable changes on the drive.** Only a few files, and each one is listed under **Changed on this drive** in the window:

- creates `portable.txt` next to `ES-DE.exe`, if it's missing;
- sets `ROMDirectory` and `MediaDirectory` in `es_settings.xml` to paths relative to the ES-DE folder (`%ESPATH%\..\Games\ROMs`);
- adds a marked section to `ES-DE\custom_systems\es_find_rules.xml` for the emulators outside the ES-DE folder. An emulator you had your own custom rule for is moved into that section, with your rules kept after the new one;
- in `retroarch.cfg`, turns folders that point into RetroArch's folder on the main machine into RetroArch's own relative form (`:\saves`);
- creates the portable-mode file or folder of the emulators you ticked.

The original of every file it changes is kept in `EMUAssistant\play-orig` on the drive.

**Keeping it on.** Exporting to the drive again replaces some of these files with the main machine's versions. EMU Assistant applies the changes again at the end of every export, and before every **Start ES-DE**, so the drive keeps working. The version the export brought becomes the new original.

**Deploy is not affected.** Deploying from a Direct play drive copies the originals, never the changed files, and leaves out the files Direct play created and the emulators it downloaded. The target machine gets exactly what it would have got without Direct play.

**Turning it off.** Press **Turn off…** in the Direct play window. The changed files get their originals back and the files Direct play created are deleted, so the drive is back as it was. Tick *Also remove the emulators downloaded for direct play* to delete those as well. Settings you changed in ES-DE or RetroArch *while playing from the drive* live in those same files and are lost; saves are kept.

<img src="docs/images/direct-play-merge.png" alt="Export from a second PC to a Direct play drive: its ROMs, media and a new console are added, a different file of the same name is kept" width="900">

**Adding ROMs from other PCs.** Export from a second PC to a Direct play drive and EMU Assistant notices that the drive belongs to another machine. It then adds that PC's **ROMs and scraped media**, into the drive's own ROM and media folders, and the **emulators you tick** (see [Adding other emulators](#adding-other-emulators)). Apart from [new consoles](#new-consoles), no ES-DE files, settings or gamelists are sent. Files already on the drive are never overwritten; a game with the same name but different content is kept and listed after Analyze. Nothing is deleted. The new consoles can be deployed from the drive like any others; their emulators show up in the Direct play report, ready to download if the drive doesn't have them. Added games appear unscraped until you scrape them in ES-DE.

<a id="new-consoles"></a>**New consoles.** ES-DE only lists a console it has an entry for. When you add games for a console of your own, one you set up in `ES-DE\custom_systems` and that the drive's ES-DE doesn't know, the side panel shows it under **New consoles**:

- **Add the console to the drive** adds your entry to the drive's `custom_systems`, with the find rules of its emulators. Without it the games are copied but ES-DE on the drive doesn't show them. Entries that are there already are never changed.
- **Add its theme art** copies the logo and artwork for that console into the themes the drive has too, where they are missing.
- If none of its emulators is on the drive, a button takes yours along.

The console stays when the drive's own machine exports again, and when Direct play is turned off. If that machine has a console of the same name, its version is used. An entry that only works on your PC (with a folder or program at a fixed place) can't be added; the panel says why.

If the drive's own machine later exports with *Delete files missing from source* on, the ROMs other PCs added are in the delete list too; the confirmation names those PCs.

**Limits**

- Windows only.
- Settings and BIOS files that an emulator keeps in your user profile (`%APPDATA%`, Documents) aren't brought to the drive.
- Only `retroarch.cfg` is rewritten. Paths inside other emulators' settings are reported, not changed.
- Which emulators need a portable-mode file is known for a short list (DuckStation, PCSX2, Dolphin, Xenia, mGBA, Cemu, Ryujinx, Citra, Azahar, Eden; RetroArch and RPCS3 always keep everything in their folder). Others are shown as *unknown*.
- Downloads aren't checked against a checksum (only EMU Assistant's own update is).
- With *Keep newer files at destination* on, a change to `es_settings.xml` or `retroarch.cfg` on the main machine reaches the drive once the main machine's file is newer than the drive's.

### 5. Update programs

<img src="docs/images/update.png" alt="Update programs screen after a check" width="900">

1. Open the **Update programs** tab. It lists ES-DE, every emulator that ES-DE's find rules locate on this machine, and the emulators in the `Emulators` folder that ES-DE has no rule for. Emulators that aren't installed don't appear and are never checked. Started from an export drive, it opens on the drive's own ES-DE folder, so you can update the emulators on the drive.
2. Press **Check for updates**. For each program you'll see the installed version, the latest release and the download size.
   - The installed version is read from the exe's properties. Eden, Eglantine, RPCS3, Xenia and RetroArch leave those empty; for them it is read from inside the exe (RPCS3 and Vita3K are compared by build number). An emulator that updated itself since is noticed.
   - *version unknown*: the program doesn't say its version anywhere EMU Assistant can read it. Build dates are compared to say whether it is probably current. After one update through EMU Assistant the version is known.
   - Programs under `Program Files` were installed with an installer and aren't listed; they're left to their own updater. Launchers such as Steam aren't listed either.
3. **Tick the programs to update.** Nothing is ticked for you. *Tick all with updates* ticks only the programs with a known newer version. For RetroArch, cores that have newer builds are updated along with it.
4. Press **Update selected**. For each program EMU Assistant downloads the release, unpacks it, saves every file it is about to replace in a backup zip, then installs. If anything goes wrong mid-way, the backup is put back automatically.

What's never overwritten: existing `.ini`, `.cfg`, `.yml` and `.toml` files, `portable.txt`, RetroArch's `config`, `saves`, `states`, `system`, `playlists` and `screenshots` folders, and ES-DE's own `ES-DE`, `ROMs` and `Emulators` folders.

<img src="docs/images/restore.png" alt="Restore window with one backup partly ticked" width="900">

**Rolling back:** press **Restore…**, tick a backup to undo that update completely, or expand it and tick single files. Restoring puts the replaced files back and deletes the files the update added. Backups go to `<ES-DE folder>\EMUAssistant\backups` (one zip per program per update, the last 3 per program are kept). That folder stays on this machine and isn't exported.

Update on your main machine, then export: the new versions travel to the drive and the handheld like any other change.

#### Where updates come from

| Program | Source |
|---|---|
| ES-DE | ES-DE's own server, git.es-de.org (portable zip) |
| RetroArch | stable builds from buildbot.libretro.com; cores from its nightly builds, like RetroArch's online updater |
| ares, Azahar, Cemu, DOSBox-Staging, DOSBox-X, DuckStation, Eglantine, Flycast, Gearboy, jgenesis, melonDS, Mesen, mGBA, NooDS, Panda3DS, PCSX2, PPSSPP, RPCS3, SameBoy, shadPS4, Snes9x, Stella, VBA-M, Vita3K, xemu, Xenia Canary, Ymir | the project's GitHub releases |
| Eden | Eden's releases at git.eden-emu.dev |

<img src="docs/images/settings.png" alt="Settings, Update sources tab" width="900">

Stable releases are used where a project has them; projects that only publish rolling builds get their newest build. For any other emulator, or to choose a different build (e.g. Eden's ROG Ally build), open **⚙ Settings > Update sources** and set a GitHub, GitLab or Gitea/Forgejo repository, or a direct download link, plus an optional file pattern such as `*windows-x64*.zip`. **Open releases page** next to each program opens its source in your browser.

GitHub allows 60 requests an hour without signing in. A check takes one request per program from GitHub (two the first time for projects that only publish test builds). If you hit the limit, add a GitHub token (no permissions needed) under **⚙ Settings > Updates**. EMU Assistant remembers GitHub's answers and asks whether they are still current; with a token, GitHub doesn't count such "unchanged" answers against the limit.

A download that is cut off (a dropped Wi-Fi connection, for example) continues where it stopped, also when you start the update again later.

### Updating EMU Assistant itself

EMU Assistant checks GitHub for a newer release each time it starts. When there is one, an **Update to x.y.z** button appears next to the version number in the top right corner. It opens the release notes, and **Update and restart** downloads the new version, swaps it in for the running one and restarts. Only `EMUAssistant.exe` is replaced. The old exe is kept as `EMUAssistant.exe.old` until the new one has started, then removed.

Before the swap, the download is checked against the SHA-256 checksum published with the release (and its size and version). If they don't match, nothing is replaced.

**From the drive to the handheld:** when you run the drive's `EMUAssistant.exe` on another machine and that machine has an older EMU Assistant (the one you last ran there, or the one in its ES-DE folder), it asks whether to replace it with the newer version from the drive.

Turn the startup check off under **⚙ Settings > General**, or check by hand under **⚙ Settings > About**. Versions up to 0.3.0 can't update themselves, so download 0.4.0 once from the [releases page](https://github.com/chucklingkoala/EMU-Assistant/releases/latest).

## The fuel can

The **Destination** panel shows how full each target drive will be once the sync completes:

<p align="center">
  <img src="docs/images/gauge.png" alt="Fuel can gauge" width="220">
  &nbsp;&nbsp;
  <img src="docs/images/tank-levels.png" alt="Fuel can at 0%, 30%, 70% and full" width="560">
</p>

- The **lower, darker liquid** is what's already on the drive.
- The **brighter, gently pulsing layer** on top is what this sync will add.
- The caption shows the fill level after the sync, how much this sync adds, and how much will be left free.
- Before you press Analyze, the numbers are an **estimate**: everything selected, as if nothing were on the drive yet. After Analyze they're exact.
- If the sync won't fit, the can turns red, shows **WON'T FIT** with the shortfall, and the copy button is disabled.
- When deploying to two drives (e.g. `C:` and an SD card), you get one can per drive.

## Options

<img src="docs/images/export-options.png" alt="Options, ES-DE and emulator panels" width="900">

The side panel holds the choices you make for each run:

| Option | Default | What it does |
|---|---|---|
| Gamelists of selected systems | on | Copies `ES-DE\gamelists\<system>` (game metadata, favourites, play counts). |
| Scraped media of selected systems | on | Copies `downloaded_media\<system>` (box art, screenshots, videos) for the **selected consoles only**. |
| Delete files missing from source | off | Mirror mode for **ROMs and media only**. Removes destination files you've deleted at the source. Emulators and ES-DE files are never deleted. You'll see the list and must confirm. Folders left empty by this are removed too. |

### Settings (⚙)

Preferences that stay the same from run to run are behind the **cog** in the top right corner. They're saved straight away.

| Tab | Setting | Default | What it does |
|---|---|---|---|
| General | Keep newer files at destination | on | Never overwrites a file that is newer at the destination, e.g. saves or configs changed on the handheld. Such files are listed after Analyze. |
| General | Verify after copy | off | Re-reads every copied file and compares it byte for byte with the source. |
| General | Check for EMU Assistant updates at startup | on | Looks for a newer release on GitHub when the program starts (see [Updating EMU Assistant itself](#updating-emu-assistant-itself)). |
| General | Handheld screen | Automatic | When [the handheld screen](#the-handheld-screen) opens: *Automatic* (on a handheld, from a drive that was deployed there before), *Always* (from any drive another PC exported) or *Never*. |
| Export / Deploy | Skip RetroArch cheats | on | Leaves out RetroArch's cheat database (tens of thousands of small files). |
| Export / Deploy | Skip RetroArch thumbnails | on | Leaves out RetroArch's own menu thumbnails. ES-DE doesn't use them. |
| Export | Copy EMUAssistant.exe to the drive | on | Puts the app on the drive, ready to deploy on the other machine. |
| Deploy | Update ES-DE's ROM and media folders | on | Points `es_settings.xml` at the new ROM and media folders when they moved. |
| Updates | Back up replaced files (zip) | on | Saves the files an update replaces so it can be restored. |
| Updates | Update RetroArch cores | on | Also updates the cores already in RetroArch's `cores` folder. |
| Updates | Keep the last N backups per program | 3 | Older backups are deleted (0 keeps all). Saves backups from Bring back are counted apart from update backups. |
| Updates | Backup folder | `<ES-DE>\EMUAssistant\backups` | Where the backup zips go. |
| Updates | GitHub token | — | Optional, for more than 60 checks an hour. `GITHUB_TOKEN` is used when set. |
| Update sources | per program | built-in | Where each program's updates come from (see [Where updates come from](#where-updates-come-from)). |
| About | | | The version, a check for updates, links to this page, the releases and the issue tracker, and the folder with the settings and logs. |

<img src="docs/images/about.png" alt="Settings, About tab" width="900">

**ES-DE section:** choose whether to copy the ES-DE application itself, its settings and custom systems, your themes, custom collections, and the small files in the root of the ROM folder.

**Emulators section:** lists the emulators used by the selected consoles.
- Emulators in active use are ticked automatically. Emulators that are only configured as an alternative are shown dimmed, and you can tick them.
- Hover over an emulator to see its folder and which consoles use it.
- **Not used by the ticked consoles** lists the other emulators in your `Emulators` folder (see [Adding other emulators](#adding-other-emulators)).
- An emulator shown with an **x** can't be copied, and the reason is given. Usually it isn't installed, or it's a Windows component such as `cmd.exe` used for script launchers.

## What gets copied

| Item | Source | Notes |
|---|---|---|
| ROMs | `<ROM folder>\<system>` | Only the consoles you tick, or only the games you pick, with their updates/DLC. |
| Gamelists | `ES-DE\gamelists\<system>` | Optional. |
| Scraped media | `ES-DE\downloaded_media\<system>` (or your custom media folder) | Optional, only for selected consoles. |
| Emulators | The emulator's folder, as found by ES-DE's find rules | The whole folder, so **BIOS files, configs, cores and saves come along**. Shared emulators like RetroArch are copied once. |
| ES-DE | The ES-DE folder | Without `Emulators\`, ROMs, media, gamelists and logs, which are handled separately. |
| ES-DE settings | `ES-DE\settings`, `custom_systems`, `scripts`, … | |
| Themes, collections | `ES-DE\themes`, `ES-DE\collections` | |

**Not copied:** consoles you didn't tick and their media; ES-DE logs; RetroArch cheats and thumbnails (unless you untick those options); emulators that resolve to Windows system folders.

Emulators that live **outside** the ES-DE folder are still copied, to the same path on the drive and target. Ones under `Program Files` are left unticked by default, because installed programs usually need their installer.

## How syncing works

- **Skip:** a file is skipped when the destination already has it with the same size and modified time. A 2-second tolerance covers FAT/exFAT timestamps.
- **Resume:** each file is written as `name.emuasist-part` and renamed only once it's complete. Cancel or unplug at any time; the next run redoes only the unfinished files and continues.
- **Small files in parallel:** files under 1 MB are copied four at a time, then the large ones one by one. Each file still goes through the part file and rename above.
- **Newer wins:** with *Keep newer files* on, a destination file newer than the source is left alone and listed for you.
- **Long paths:** paths over 260 characters are handled.
- **Re-check:** after every copy, EMU Assistant re-analyzes automatically so the columns and gauge reflect the drive's real state.

## Tips & troubleshooting

- **An emulator shows "not installed":** ES-DE couldn't find it with its find rules either. Check that it's in the `Emulators\` folder under the name ES-DE expects (see the ES-DE user guide).
- **An emulator says *no launch command*:** ES-DE doesn't know it, so ES-DE can't start it. You can still copy and update it. This happens with newer emulators and forks ES-DE doesn't ship rules for, such as Eglantine. Teach ES-DE about it with two files in `ES-DE\custom_systems`:
  - `es_find_rules.xml`, where to find it:
    ```xml
    <ruleList>
        <emulator name="EGLANTINE">
            <rule type="staticpath">
                <entry>%ESPATH%\Emulators\eglantine\eglantine.exe</entry>
            </rule>
        </emulator>
    </ruleList>
    ```
  - `es_systems.xml`, which system uses it: copy that system's `<system>` entry from `resources\systems\windows\es_systems.xml` and add a line such as `<command label="Eglantine (Standalone)">%EMULATOR_EGLANTINE% -f -g %ROM%</command>`. A custom entry replaces the bundled one, so keep its other commands.

  Then pick it in ES-DE (**Other settings > Alternative emulators**) to make it the default, or leave it as an alternative and tick it in EMU Assistant's Emulators panel. When you add the emulator to a drive, EMU Assistant adds these entries to the ES-DE on the drive too.
  Programs without an update source that ship their own updater are marked *updates itself*.
- **Eglantine's daily builds:** updates use its stable releases. For the dailies, set the file pattern under **Update sources** to `eglantine_daily-*_windows-x86_64.zip`.
- **A system is missing from the list:** only systems with at least one game file are shown. Folders containing only `systeminfo.txt` don't count.
- **`noload.txt`:** systems that ES-DE skips because of a `noload.txt` file are flagged in the list.
- **Check what EMU Assistant sees without the GUI:**
  ```
  EMUAssistant.exe --dump "D:\Emulation\ES-DE"
  ```
  This prints the detected ROM and media folders, every system with its emulators, and where each emulator was found. Add `--games` to also list every game with the updates and DLC matched to it.
- **Start ES-DE from a Direct play drive** (for a desktop shortcut):
  ```
  E:\EMUAssistant.exe --play [E:\]
  ```
  This applies the Direct play changes again if an export replaced any, then starts ES-DE from the drive. The folder defaults to the one the exe is in. The exit code is 0 when ES-DE started, and 2 when it didn't (no package there, or Direct play is off).
- **Open the handheld screen** (for a shortcut in Steam):
  ```
  EMUAssistant.exe --handheld [E:\]
  ```
  Without a folder it uses the drive the exe is on, or looks for a drive with an export.
- **Check for updates without the GUI:**
  ```
  EMUAssistant.exe --check-updates "D:\Emulation\ES-DE"
  ```
- **Export without the GUI** (for a scheduled sync):
  ```
  EMUAssistant.exe --export [--profile "ROG Ally"] [--dest E:\] ["D:\Emulation\ES-DE"]
  ```
  This exports the selection you last used in the window, or the profile's, to its destination. It copies only and never deletes anything on the drive, even if *Delete files missing from source* was on. On a [Direct play](#4-direct-play-run-es-de-straight-from-the-drive) drive set up by another PC it adds only this PC's ROMs and media, its new consoles, and the emulators you ticked that the drive lacks. A selection [chosen by rules](#filling-the-drive-by-rules) is worked out again first. The exit code is 0 when it finished, 1 when some files failed, and 2 when it didn't start (no such profile, the drive isn't plugged in, not enough space, or the games your rules always take don't fit). Each run writes a log to `%APPDATA%\EMUAssistant\logs` (the last 10 are kept).
  To run it every night with Windows Task Scheduler: `schtasks /create /tn "EMU Assistant export" /sc daily /st 03:00 /tr "\"C:\Tools\EMUAssistant.exe\" --export --profile \"ROG Ally\""`.
- **An update says the download doesn't contain the program:** the project changed its file names. Open **⚙ Settings > Update sources** and adjust the file pattern.
- Your last ES-DE folder, destination, selection, profiles and settings are remembered in `%APPDATA%\EMUAssistant\config.json`. Settings from earlier versions (`%APPDATA%\EMU Assistant`) are picked up automatically. To keep them somewhere else (for a test, or a portable setup), set the environment variable `EMUASSISTANT_CONFIG_DIR` to a folder.

## Building from source

Requires Rust (stable) on Windows. To embed the exe icon on the GNU toolchain, `windres` must be on `PATH`; without it the build still works but the exe uses the default icon.

```
git clone https://github.com/chucklingkoala/EMU-Assistant.git
cd EMU-Assistant
cargo build --release
# -> target\release\EMUAssistant.exe
cargo test
```

**Releasing a new version:** set `version` in `Cargo.toml` (e.g. `0.5.0`), commit and push, then push a matching tag (`git tag v0.5.0` and `git push origin v0.5.0`). The build workflow checks that the tag matches `Cargo.toml`, builds the exe and publishes the release with its SHA-256 checksum. Every copy of EMU Assistant offers the update on its next start.

**Signing:** a signed exe shows the publisher instead of a SmartScreen warning. The build workflow signs the exe when two repository secrets are set: `SIGNING_CERT_PFX` (the code signing certificate as a `.pfx` file, base64-encoded) and `SIGNING_CERT_PASSWORD`. Without them the step is skipped. Open-source projects can get free signing from the [SignPath Foundation](https://signpath.org); their GitHub action would replace the signing step.

<details>
<summary>Project layout</summary>

```
src/
  main.rs            entry point, window setup, --dump, --check-updates, --export, --play,
                     --handheld
  ui/                egui interface: mod.rs (state and jobs), one file per screen and window
                     (play_view.rs: the Direct play window; handheld.rs: what the handheld
                     screen does, handheld_view.rs: what runs behind it, and
                     handheld_main.rs, _screens.rs, _list.rs: how it looks)
  select.rs          default selections, emulators that go along, sizes, space checks
  export.rs          an export run (window and --export), also adding ROMs to a Direct play drive
  bringback.rs       finding and copying saves back, with their backup
  extras.rs          emulators the drive lacks, and registering them with the drive's ES-DE
  consoles.rs        custom consoles the drive's ES-DE lacks, with their theme art
  fill.rs            choosing games by rules
  dropped.rs         games on the drive that are no longer selected, and removing them
  gamepad.rs         gamepad input for the handheld screen (XInput)
  here.rs            what the destination has already, for the sizes on that screen
  device.rs          screen size, touch and battery of this machine
  play.rs            Direct play: drive check, enable / turn off, the list of changed files,
                     what Deploy reads instead
  gauge.rs           fuel-can widget
  gauge_geom.rs      liquid-surface geometry for the can sprites
  scan.rs            reads an ES-DE install into systems / emulators / groups
  games.rs           splits a system folder into games, matches updates/DLC to them
  esde/              parsers for es_settings, es_systems, es_find_rules, gamelist.xml and
                     custom collections
  plan.rs            selection -> copy groups -> diff against destination (export, deploy with the
                     Direct play overlay, merge of another PC's ROMs)
  sync.rs            copying (atomic .part + rename, mtime, verify, delete)
  manifest.rs        the package description stored on the drive, with the Direct play state
  deploy.rs          es_settings.xml fix-up on the target
  drives.rs          drive list and free space (Win32)
  update/            Update mode: sources.rs (where releases come from), http.rs (answer cache,
                     resumable downloads), app.rs (self-update),
                     archive.rs (zip/7z, backup zips), version.rs (installed versions)
  paths.rs, fsutil.rs, config.rs
assets/              fuel-can sprites (generated)
examples/make_tank_sprites.rs   regenerates the sprites from "emu tank.jpg"
build.rs             embeds Icon/EMU Assistant.png as the exe icon
```

`cargo run --example make_tank_sprites` cuts the empty and full cans out of `emu tank.jpg` and writes a preview to `target/tank_preview.png`. To use your own artwork, replace `assets/tank_empty.png` and `assets/tank_full.png` with transparent PNGs of the same size. The liquid line is tuned in `src/gauge_geom.rs`.
</details>

## Credits

Created by [ChucklingKoala](https://github.com/chucklingkoala), developed together with [Claude](https://claude.com/claude-code) (Anthropic).

Built for [ES-DE (EmulationStation Desktop Edition)](https://es-de.org). EMU Assistant is an independent tool and is not affiliated with the ES-DE project.

## License

EMU Assistant is released under the [MIT License](LICENSE).
