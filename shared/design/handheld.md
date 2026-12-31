# Handheld screens

The Windows handheld view and the Android app show the same screens, in the same order, with the same words and colours. Change this page first when the look or the flow changes, then both apps.

| | Windows | Android |
|---|---|---|
| Colours | [theme.rs](../../src/ui/theme.rs) | [Look.kt](../../android/app/src/main/java/com/chucklingkoala/emuassistant/Look.kt) |
| Buttons, lists, space bar | [handheld_list.rs](../../src/ui/handheld_list.rs) | [Look.kt](../../android/app/src/main/java/com/chucklingkoala/emuassistant/Look.kt) |
| Large button screens | [handheld_main.rs](../../src/ui/handheld_main.rs) | [MainScreens.kt](../../android/app/src/main/java/com/chucklingkoala/emuassistant/MainScreens.kt) |
| List screens | [handheld_screens.rs](../../src/ui/handheld_screens.rs) | [ListScreens.kt](../../android/app/src/main/java/com/chucklingkoala/emuassistant/ListScreens.kt) |
| Flow and cursor | [handheld.rs](../../src/ui/handheld.rs) | [Flow.kt](../../android/app/src/main/java/com/chucklingkoala/emuassistant/Flow.kt) |

## Colours

[handheld.json](handheld.json) holds the values. A test in each app compares its own colours with that file, so a change in one place fails the build of the other.

- `accent` marks the selection, values and what is about to be copied.
- `good` is for what is here already and for a copy that went well, `warn` for what needs attention, `bad` for what stops the copy.
- `purple` fills ticked boxes and progress.

## Parts

| Part | Size | Rules |
|---|---|---|
| Large button | full width, at least 62 high | Title 20 in white, second line 14 in `accent`. |
| Small button | at least 120 × 44 | Text 16. Side by side, below the large ones. |
| List row | 34 on Windows, 40 on Android | Title 16, note 14 at the right, every other row in `faint`. |
| Tick box | 18 | `purple` with an `accent` border when on, `deep` with a grey border when off. |
| Selection | border 2 to 3 in `accent` | Filled with `active`. |
| Space bar | 12 high | Used space, then what is to be copied in `accent`, or in `bad` when it doesn't fit. |

Sizes are points on Windows and dp or sp on Android. Both use Ubuntu Light and corners of 5.

## Controller

| Button | Does |
|---|---|
| A | Presses the selected button or ticks the row. |
| B | Goes back. While copying it asks whether to stop. One press never stops a copy. |
| X | Consoles: the games. Games: the filters. Get games or Manage games: the details. |
| LB, RB | A page up or down in a list. |
| Left, right | Games sorted by name: the previous or next letter. Consoles: right opens the games. |
| Y | Windows only: the full window. |

The first button that can be pressed is selected when a screen opens. When a screen asks something, the answer that changes nothing comes first. Up from the first row goes to the buttons above the list.

## Screens

```text
Home ─┬─ Get games ─┬─ Details      (Manage games on Android)
      │             └─ Copying ── Done ── Home
      ├─ Choose consoles and games ── Consoles ── Games
      └─ More
```

- **Home** shows the space bar and the large buttons once the drive is open. Without a drive it says what to do first.
- **Get games** says what would be copied, what stays, and what stops it. Nothing is written before **Copy to this device**.
- **Copying** shows progress, speed and time left, and **Stop…**.
- **Done** says one of **Your games are ready**, **Stopped** or **That didn't go well**. Android also has **Your games are ready, but something is missing**, for when only titles or artwork failed.

## Where Android differs

- The drive has to be opened with a button, because Android asks for permission each time. Taking it over from Android has a screen of its own.
- **More** holds the folders, emulators, log and a view of the drive's folders. There are no profiles, saves, backups, fill rules or direct play yet.
- Updates and DLC in folders such as `_Updates` are listed as games of their own. Windows attaches them to their game.
- **Home** offers **Get the theme of your PC** while this device lacks it. It copies right away, and **Done** then says **Your theme is ready**. Windows copies themes with the rest of ES-DE.
- **Get games** is called **Manage games**, because the ticks say what the device should have. Games that are here are ticked, and unticking removes them. As on Windows, **Not now** comes before the button that deletes, only files that are the same as on the drive go, and saves stay.
- **Consoles** adds to the note what will happen: **3 to copy** in `accent`, **2 to remove** in `warn`, or **here** in `good`. **As it is here** takes back all changes. **Games** marks what is here, will be copied, will be removed or was copied before.
- The space bar shows what is to be removed in `warn`.
- For touch, an arrow at the end of a row does what X does.
