package com.chucklingkoala.emuassistant

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import com.chucklingkoala.emuassistant.usb.label

// The screens with large buttons: the first one, getting games, and how a copy goes and ended.
// Wording and order follow the Windows app's src/ui/handheld_main.rs.

/** Opens Android's folder picker. */
internal typealias PickFolder = (Slot) -> Unit

@Composable
internal fun Top(model: ProbeModel) = Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    Image(painterResource(R.drawable.goose), null, Modifier.size(30.dp))
    Say("EMU Assistant", Color.White, 19, Modifier.weight(1f), lines = 1)
    if (model.entries != null) model.devices.firstOrNull()?.let {
        Say("From drive: ${it.productName?.trim() ?: "USB drive"}", Look.GRAY, 14, lines = 1)
    }
}

@Composable
internal fun Hints(screen: Screen) = Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(6.dp)) {
    @Composable fun hint(button: String, what: String, color: Color) {
        Say(button, color, 14, lines = 1)
        Say(what, size = 14, modifier = Modifier.padding(end = 10.dp), lines = 1)
    }
    hint("A", "Select", Look.GOOD)
    hint("B", "Back", Look.BAD)
    when (screen) {
        Screen.GET -> hint("X", "Details", Look.BLUE)
        Screen.CONSOLES -> hint("X", "Games", Look.BLUE)
        Screen.GAMES -> hint("X", "Filters", Look.BLUE)
        Screen.LOG, Screen.BROWSE -> hint("X", "To the buttons", Look.BLUE)
        else -> {}
    }
    if (screen.list) hint("LB RB", "Page", Look.TEXT)
    if (screen == Screen.GAMES) hint("Left / right", "Letter", Look.TEXT)
}

@Composable
internal fun Room(model: ProbeModel, modifier: Modifier = Modifier) = model.space?.let {
    val reviewed = model.preview != null
    SpaceBar(if (model.onCard) "SD card" else "This device", it, if (reviewed) model.previewBytes else model.addBytes,
        if (reviewed) model.previewFreed else model.dropBytes, !reviewed, modifier)
}

@Composable
internal fun Waiting(text: String) = Row(Modifier.heightIn(min = 24.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    Spinner()
    Say(text, Look.GRAY, lines = 1)
}

@Composable
internal fun HomeScreen(model: ProbeModel, keys: Keys, pick: PickFolder) = ButtonPage(keys) {
    val flow = model.flow
    val open = model.entries != null
    val setup = @Composable {
        if (model.destination == null) Big("Set up this device", "Choose where your games go. Do this before you plug in the drive.") { flow.open(Screen.FOLDERS) }
        else if (model.esDeFolder == null) Big("Get titles and artwork too", "Choose the ES-DE folder of this device") { pick(Slot.ES_DE) }
    }
    if (open) {
        Room(model)
        if (model.problem.isNotEmpty()) Say(model.problem, Look.BAD)
        if (model.consoles.isEmpty()) {
            Say(model.status, Look.WARN)
            Big("Get files", if (model.chosenGames == 0) "Nothing chosen yet" else "${count(model.chosenGames, "file")}, ${formatBytes(model.chosenBytes)}",
                model.chosenGames > 0 && !model.working) { flow.open(Screen.GET) }
            Big("Choose files", "Look through the folders of the drive") { flow.open(Screen.BROWSE) }
        } else {
            Big("Manage games", when {
                !model.compared -> "Looking at what is here already…"
                model.addGames + model.dropGames > 0 -> listOfNotNull(
                    if (model.addGames > 0) "${count(model.addGames, "game")} to copy, ${formatBytes(model.addBytes)}" else null,
                    if (model.dropGames > 0) "${count(model.dropGames, "game")} to remove, ${formatBytes(model.dropBytes)}" else null).joinToString("   ")
                model.chosenGames == 0 -> "Nothing chosen yet"
                else -> "All ${count(model.chosenGames, "game")} you ticked ${if (model.chosenGames == 1) "is" else "are"} here"
            }, model.compared && model.chosenGames + model.dropGames > 0 && !model.working) { flow.open(Screen.GET) }
            Big("Choose consoles and games", "${model.picks.keys.count { it.isNotEmpty() }} of ${model.consoles.size} consoles, ${formatBytes(model.chosenBytes)}", model.compared) {
                flow.open(Screen.CONSOLES)
            }
        }
        model.theme?.takeIf { it.todo.isNotEmpty() }?.let { plan ->
            val short = model.themeShortage
            Big("Get the theme of your PC", "${plan.theme.title}, ${formatBytes(plan.bytes)}" +
                if (short > 0) ". Free up ${formatBytes(short)} first" else ". Close ES-DE first if it is open",
                short == 0L && !model.working) { model.getTheme() }
        }
        setup()
    } else if (model.busy) {
        Waiting("Opening the drive…")
        Say(model.report.lines().last(), Look.GRAY, 13)
    } else {
        val blocked = model.blocked
        if (model.devices.isEmpty()) {
            if (model.destination == null) setup()
            Say(model.hint)
            if (model.destination == null && model.storageHint.isNotEmpty()) Say(model.storageHint, Look.GRAY, 13)
        }
        if (model.problem.isNotEmpty()) Say(model.problem, Look.BAD)
        if (blocked != null) {
            Say("Android is using this drive itself, so EMU Assistant can't read it yet.", Look.WARN)
            Big("Take over the drive…", blocked.label()) { flow.open(Screen.EXCLUSIVE) }
        }
        model.devices.forEach { drive ->
            Big(if (blocked == null) "Open the drive" else "Try again", drive.label()) { model.start(drive) }
        }
        if (model.devices.isEmpty()) Big("Look again") { model.scan() }
        if (model.devices.isNotEmpty() || model.destination != null) setup()
        if (model.needed.isNotEmpty()) Big("Install emulators", model.needed.joinToString { it.name } + " for the games you copied") { flow.open(Screen.EMULATORS) }
    }
    Side {
        Small("More…") { flow.open(Screen.MORE) }
        if (open) Small("Close drive", !model.copying) { model.closeDrive() }
        if (model.working) {
            Waiting(model.status)
            Small("Stop") { model.stop() }
        }
    }
}

/** Taking the drive from Android can damage files of a drive that is in use, so it is asked first. */
@Composable
internal fun ExclusiveScreen(model: ProbeModel, keys: Keys) = ButtonPage(keys) {
    val drive = model.blocked
    Say("Take over the drive?", Color.White, 22)
    Say("Android may disconnect its own storage driver from ${drive?.label() ?: "the drive"}. EMU Assistant only reads it.")
    Say("If another app is using the drive right now, its files can be damaged. Go on only if the drive is unmounted and nothing else uses it.", Look.WARN)
    Big("Not now") { model.flow.back() }
    Big("Nothing else uses it, go on", enabled = drive != null) { drive?.let(model::retryExclusive) }
}

@Composable
internal fun GetScreen(model: ProbeModel, keys: Keys, pick: PickFolder) {
    val flow = model.flow
    val batch = model.preview
    LaunchedEffect(batch == null, model.working, model.problem) { if (model.problem.isEmpty()) model.review() }
    ButtonPage(keys, { if (batch != null) flow.open(Screen.DETAILS) }) {
        Say(if (model.consoles.isEmpty()) "Get files" else "Manage games", Color.White, 22)
        Room(model)
        if (batch == null) {
            if (model.working) Waiting(model.status)
            else Say(model.problem.ifEmpty { "Nothing chosen." }, Look.BAD)
        } else {
            val info = model.previewInfo
            Say((if (batch.todo.isEmpty()) "No new files" else "${count(batch.todo.size, "file")} to copy, ${formatBytes(batch.bytes)}") +
                (if (batch.same.isEmpty()) "" else ". ${count(batch.same.size, "file")} ${if (batch.same.size == 1) "is" else "are"} here already") +
                " · to ${model.destinationLabel}")
            if (batch.kept.isNotEmpty()) Say(if (batch.kept.size == 1) "1 file here is different and stays." else "${batch.kept.size} files here are different and stay.", Look.GRAY)
            when {
                info == null && model.destination != null && model.esDeFolder == null ->
                    Big("Get titles and artwork too", "Choose the ES-DE folder of this device") { pick(Slot.ES_DE) }
                info == null -> Say("Titles and artwork are only copied into ES-DE's folders. Choose those under More.", Look.GRAY)
                !model.artReady -> Say("ES-DE keeps its artwork in ${model.movedMedia}. Choose that folder under More to get artwork too.", Look.WARN)
            }
            val drop = model.previewDrop
            if (drop != null) Say("To remove from this device: ${count(drop.games, "game")}, ${formatBytes(drop.bytes + drop.artBytes)}" +
                (if (drop.art.isEmpty()) "" else " with artwork") + ". ${if (drop.games == 1) "It stays" else "They stay"} on the drive, and saves stay here. Details lists the files.", Look.BAD)
            if (batch.todo.any { it.bytes >= GIB4 }) Say("Some files are 4 GB or larger. An SD card formatted as FAT32 can't hold them.", Look.WARN)
            val missing = model.missing(batch.items)
            if (info != null || missing.isNotEmpty()) Side {
                if (info != null && info.described > 0) Tick(model.withInfo, "Game info for ${count(info.described, "game")}") { model.chooseInfo(!model.withInfo) }
                if (info != null && info.artwork.isNotEmpty()) Tick(model.withArt, "Artwork, ${count(info.artwork.size, "file")}, ${formatBytes(info.bytes)}") { model.chooseArt(!model.withArt) }
                if (missing.isNotEmpty()) Tick(model.useOfflineApks, "Look for ${missing.joinToString { it.name }} on the drive") { model.useOfflineApks = !model.useOfflineApks }
            }
            val short = model.shortage()
            if (short > 0) Say("Not enough space. Free up ${formatBytes(short)}, or choose fewer games.", Look.BAD)
            val copies = batch.todo.isNotEmpty() || model.infoWork
            // removing is never the button that is ready under the thumb
            if (drop != null) Big("Not now") { flow.back() }
            Big(when {
                drop != null -> if (copies) "Copy and remove" else "Remove from this device"
                batch.todo.isEmpty() && model.infoWork -> "Add game info and artwork"
                else -> "Copy to this device"
            }, if (model.infoWork || drop != null) "Close ES-DE first if it is open" else "",
                short == 0L && !model.working && (copies || drop != null)) { model.confirmCopy() }
        }
        Side {
            Small("Back") { flow.back() }
            Small("Details", batch != null) { flow.open(Screen.DETAILS) }
            Small("Choose games") { flow.open(if (model.consoles.isEmpty()) Screen.BROWSE else Screen.CONSOLES) }
        }
    }
}

@Composable
internal fun WorkingScreen(model: ProbeModel, keys: Keys) = ButtonPage(keys) {
    val flow = model.flow
    Say(if (model.removing) "Removing…" else if (model.current.isEmpty()) "Getting ready…" else "Copying…", Color.White, 24)
    Box(Modifier.fillMaxWidth().height(30.dp).clip(Look.ROUND).background(Look.DEEP), Alignment.CenterStart) {
        LinearProgressIndicator({ model.progress }, Modifier.fillMaxSize(), color = Look.PURPLE, trackColor = Look.DEEP,
            strokeCap = StrokeCap.Butt, gapSize = 0.dp, drawStopIndicator = {})
        Say(model.status, Color.White, 14, Modifier.padding(horizontal = 10.dp), lines = 1)
    }
    Say(model.current, Look.GRAY, lines = 1)
    Say("Leave the drive plugged in.")
    if (flow.askStop) {
        Say("Stop? What is done already stays, and the next time goes on from there.", Look.WARN)
        Big("Go on") { flow.askStop = false }
        Big("Stop") {
            flow.askStop = false
            model.stop()
        }
    } else Side { Small("Stop…") { flow.askStop = true } }
}

@Composable
private fun Reasons(why: List<String>, most: Int) {
    why.take(most).forEach { Say(it, lines = 2) }
    if (why.size > most) Say("and ${why.size - most} more. The whole log is under More.", Look.GRAY)
}

@Composable
internal fun DoneScreen(model: ProbeModel, keys: Keys) = ButtonPage(keys) {
    when (val o = model.flow.outcome) {
        is Outcome.Good -> {
            Say(o.title, Look.GOOD, 24)
            Say(o.text)
        }
        is Outcome.Partly -> {
            Say("Your games are ready, but something is missing", Look.WARN, 24)
            Say(o.text)
            Reasons(o.why, 2)
            Say("Open Manage games again for the rest.")
        }
        is Outcome.Bad -> {
            Say("That didn't go well", Look.BAD, 24)
            Reasons(o.why, 4)
        }
        else -> {
            Say("Stopped", Look.WARN, 24)
            Say("What was done already stays. Start it again to go on.")
        }
    }
    Room(model)
    Big("OK") { model.flow.back() }
}
