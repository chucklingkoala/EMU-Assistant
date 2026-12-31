package com.chucklingkoala.emuassistant

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

// The screens that are lists. They follow the Windows app's src/ui/handheld_screens.rs.

/** A list screen: what it is, the list, and below it the Back button. */
@Composable
internal fun ListPage(model: ProbeModel, title: String, right: String = "", text: String = "", textColor: Color = Look.TEXT,
                      room: Boolean = false, back: () -> Unit = { model.flow.back() }, list: @Composable ColumnScope.() -> Unit) = Column(Modifier.fillMaxSize()) {
    Heading(title, right)
    if (text.isNotEmpty()) Say(text, textColor, modifier = Modifier.padding(bottom = 6.dp))
    list()
    Row(Modifier.fillMaxWidth().padding(top = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        FootButton("Back", back)
        if (model.working) {
            Row(Modifier.weight(1f)) { Waiting(model.status) }
            FootButton("Stop") { model.stop() }
        } else if (room) Room(model, Modifier.weight(1f))
    }
}

@Composable
internal fun ConsolesScreen(model: ProbeModel, keys: Keys, st: ListState) {
    val consoles = model.consoles
    val picked = model.picks.keys.count { it.isNotEmpty() }
    ListPage(model, "Consoles", "$picked of ${consoles.size}, ${formatBytes(model.chosenBytes)} in all", model.problem, Look.BAD, room = true) {
        PadList(keys, st, listOf("All", "None", "As it is here"), consoles.size, { i ->
            val c = consoles[i]
            val chosen = model.chosen[c.path]
            val total = model.totals[c.path]
            val size = if (chosen != null) (if (total != null && total > chosen.games) "${chosen.games} of $total games" else count(chosen.games, "game")) + ", ${formatBytes(chosen.bytes)}"
                else "${count(c.files.toInt(), "file")}, ${formatBytes(c.bytes)}"
            val add = model.adding[c.path]?.size ?: 0
            val drop = model.dropping[c.path]?.size ?: 0
            val (state, color) = when {
                add > 0 && drop > 0 -> ", $add to copy, $drop to remove" to Look.WARN
                drop > 0 -> ", $drop to remove" to Look.WARN
                add > 0 -> ", $add to copy" to Look.ACCENT
                chosen == null -> "" to Look.GRAY
                (model.tallyOf(c)?.art ?: 0) > 0 -> ", here, artwork missing" to Look.WARN
                else -> ", here" to Look.GOOD
            }
            Line(c.title, size + state, noteColor = color, tick = chosen != null, opens = true)
        }) { hit ->
            when (hit) {
                is Hit.Tool -> if (hit.at == 2) model.resetPicks() else model.chooseConsoles(hit.at == 0)
                is Hit.Row -> model.toggle(consoles[hit.at])
                is Hit.Right -> model.openGames(consoles[hit.at])
                is Hit.More -> model.openGames(consoles[hit.at])
                is Hit.Left -> {}
            }
        }
    }
}

@Composable
internal fun GamesScreen(model: ProbeModel, keys: Keys, st: ListState) {
    val console = model.console ?: return
    val games = model.games
    val mine = model.picks[console.path].orEmpty()
    if (games == null) return ListPage(model, console.title, text = model.problem, textColor = Look.BAD) { Spacer(Modifier.weight(1f)) }
    val view = model.view
    val device = model.installed[console.path].orEmpty()
    val rows = remember(games, view, model.before, device) { view.rows(games, model.before, device.keys) }
    ListPage(model, console.title, "${mine.size} of ${count(games.size, "game")}, ${formatBytes(model.chosen[console.path]?.bytes ?: 0)}",
        model.problem, Look.BAD, room = true) {
        val tools = listOf("All", "None", view.show.text, "Sort: ${view.sort.text}", if (view.rating == 0) "Any rating" else "${view.rating}% or better")
        PadList(keys, st, tools, rows.size, { i ->
            val g = rows[i]
            val (state, color) = when {
                g.key in device -> if (g.key in mine) "is here" to Look.GOOD else "will be removed" to Look.WARN
                g.entries.all { it.name.lowercase() in model.here } -> "another version is here" to Look.WARN
                g.key in mine -> "will be copied" to Look.ACCENT
                else -> (if (g.key in model.before) "copied before" else null) to Look.GRAY
            }
            val bytes = g.bytes ?: (mine[g.key] ?: device[g.key])?.sumOf { it.bytes }
            val about = listOfNotNull(g.meta?.rating?.let { "${(it * 100 + 0.5f).toInt()}%" },
                playTime(g.meta?.playSeconds ?: 0).takeIf { it.isNotEmpty() }?.let { "played $it" },
                bytes?.let(::formatBytes), state)
            Line((if (g.meta?.favorite == true) "★ " else "") + g.title, about.joinToString("   "),
                noteColor = color, tick = g.key in mine)
        }) { hit ->
            when (hit) {
                // these are for the games that are listed
                Hit.Tool(0) -> model.choose(console, rows, true)
                Hit.Tool(1) -> model.choose(console, rows, false)
                Hit.Tool(2) -> model.view = view.nextShow()
                Hit.Tool(3) -> model.view = view.nextSort()
                is Hit.Tool -> model.view = view.nextRating()
                is Hit.Row -> rows[hit.at].let { model.choose(console, listOf(it), it.key !in mine) }
                is Hit.Left -> if (view.sort == Sort.NAME) st.jump(nextLetter(rows.map { it.title }, hit.at, false))
                is Hit.Right -> if (view.sort == Sort.NAME) st.jump(nextLetter(rows.map { it.title }, hit.at, true))
                is Hit.More -> st.focusTools()
            }
        }
    }
}

@Composable
internal fun DetailsScreen(model: ProbeModel, keys: Keys, st: ListState) {
    val batch = model.preview
    val info = model.previewInfo
    val drop = model.previewDrop
    val lines = remember(batch, info, drop) {
        buildList {
            fun part(title: String, items: List<Line>) {
                if (items.isNotEmpty()) { add(head("$title (${items.size})")); addAll(items) }
            }
            drop?.let { d ->
                part("To remove from this device", d.files.map { Line(it.relative, formatBytes(it.bytes), color = Look.BAD) })
                part("Artwork to remove", d.art.map { Line(it.relative, formatBytes(it.bytes), color = Look.BAD) })
            }
            batch?.let { b ->
                part("To copy", b.todo.map { Line(it.relative, formatBytes(it.bytes)) })
                part("Different here, so they stay", b.kept.map { Line(it.relative, "${formatBytes(it.there ?: 0)} here, ${formatBytes(it.bytes)} on the drive", noteColor = Look.WARN) })
                part("Here already", b.same.map { Line(it.relative, formatBytes(it.bytes)) })
            }
            info?.let { part("Artwork", it.artwork.map { a -> Line(a.relative, formatBytes(a.bytes)) }) }
        }
    }
    ListPage(model, "Details", batch?.let { "${count(it.todo.size, "file")}, ${formatBytes(it.bytes)}" }.orEmpty(), room = true) {
        PadList(keys, st, emptyList(), lines.size, { lines[it] }) {}
    }
}

/** A list of things to do, one per line. */
@Composable
private fun ColumnScope.Acts(keys: Keys, st: ListState, rows: List<Pair<Line, () -> Unit>>) =
    PadList(keys, st, emptyList(), rows.size, { rows[it].first }) { if (it is Hit.Row) rows[it.at].second() }

@Composable
internal fun MoreScreen(model: ProbeModel, keys: Keys, st: ListState) {
    val context = LocalContext.current
    val flow = model.flow
    ListPage(model, "More", "EMU Assistant ${BuildConfig.VERSION_NAME}") {
        Acts(keys, st, buildList {
            add(Line("Where the games go", model.destinationLabel, noteColor = Look.ACCENT) to { flow.open(Screen.FOLDERS) })
            add(Line("Copy game info: titles, descriptions, ratings", tick = model.withInfo) to { model.chooseInfo(!model.withInfo) })
            add(Line("Copy artwork: covers, screenshots, videos", tick = model.withArt) to { model.chooseArt(!model.withArt) })
            model.theme?.let { plan ->
                val (note, color) = when {
                    plan.missing -> "not on this drive" to Look.GRAY
                    plan.other -> "another version is here" to Look.WARN
                    plan.here -> "is here" to Look.GOOD
                    model.themeShortage > 0 -> "free up ${formatBytes(model.themeShortage)} first" to Look.BAD
                    else -> "${formatBytes(plan.bytes)} to copy" to Look.ACCENT
                }
                add(Line("Theme of your PC: ${plan.theme.title}", note, noteColor = color) to { model.getTheme() })
            }
            add(Line("Emulators", if (model.needed.isEmpty()) "" else "${model.needed.size} to install", noteColor = Look.WARN) to { flow.open(Screen.EMULATORS) })
            model.esDe?.let { app ->
                add(Line("Start ES-DE", app.version) to {
                    context.packageManager.getLaunchIntentForPackage(app.id)?.let { runCatching { context.startActivity(it) } }
                    Unit
                })
            }
            if (model.entries != null) add(Line("Folders of the drive", "pick files by hand") to { flow.open(Screen.BROWSE) })
            add(Line("Log", model.saveStatus) to { flow.open(Screen.LOG) })
        })
    }
}

@Composable
internal fun FoldersScreen(model: ProbeModel, keys: Keys, st: ListState, pick: PickFolder) {
    val moved = model.movedMedia
    val (text, color) = when {
        model.folderError.isNotEmpty() -> model.folderError to Look.BAD
        model.destination == null -> "Choose the ROM folder ES-DE uses, one level above the console folders. For a folder on an SD card, unplug the drive first." to Look.TEXT
        model.esDeFolder == null -> "For titles and artwork, choose ES-DE's own folder too. It is usually called ES-DE, on the internal storage." to Look.TEXT
        !model.artReady -> "ES-DE keeps its artwork in $moved. Choose that folder for the artwork too." to Look.WARN
        else -> "Everything is set up." to Look.GOOD
    }
    ListPage(model, "Where the games go", text = text, textColor = color, room = true) {
        Acts(keys, st, buildList {
            fun folder(title: String, label: String, slot: Slot) = add(Line(title, label, noteColor = Look.ACCENT) to { pick(slot) })
            folder("ROM folder", model.destinationLabel, Slot.ROMS)
            folder("ES-DE folder", model.esDeLabel.ifEmpty { "not chosen" }, Slot.ES_DE)
            folder("Artwork folder", model.mediaLabel.ifEmpty { if (moved == null) "in the ES-DE folder" else "not chosen" }, Slot.MEDIA)
            if (model.destination != null) add(Line("Put games in Downloads instead") to { model.chooseDestination(null) })
            if (model.esDeFolder != null) add(Line("Forget the ES-DE folder", "no titles and artwork") to { model.chooseDestination(null, Slot.ES_DE) })
            if (model.mediaLabel.isNotEmpty()) add(Line("Forget the artwork folder") to { model.chooseDestination(null, Slot.MEDIA) })
        })
    }
}

@Composable
internal fun BrowseScreen(model: ProbeModel, keys: Keys, states: MutableMap<String, ListState>) {
    val entries = model.entries.orEmpty()
    val folder = model.folder
    val mine = model.picks[""].orEmpty()
    val up: () -> Unit = { if (folder.isEmpty()) model.flow.back() else model.browse(folder.substringBeforeLast('/', "")) }
    fun path(name: String) = if (folder.isEmpty()) name else "$folder/$name"
    ListPage(model, "/$folder", "${count(mine.size, "file")} picked", model.problem, Look.BAD, room = true, back = up) {
        key(folder) {
            PadList(keys, states.getOrPut(folder) { ListState() }, listOf("Up", "Clear", "Get files"), entries.size, { i ->
                val e = entries[i]
                if (e.directory) Line(e.name, opens = true) else Line(e.name, formatBytes(e.size), tick = path(e.name) in mine)
            }) { hit ->
                when (hit) {
                    Hit.Tool(0) -> up()
                    Hit.Tool(1) -> mine.keys.forEach { model.toggleFile(it, 0) }
                    is Hit.Tool -> if (model.chosenGames > 0) model.flow.open(Screen.GET)
                    is Hit.Left -> up()
                    is Hit.Row, is Hit.Right, is Hit.More -> {
                        val e = entries[when (hit) { is Hit.Row -> hit.at; is Hit.Right -> hit.at; else -> (hit as Hit.More).at }]
                        if (e.directory) model.browse(path(e.name)) else if (hit is Hit.Row) model.toggleFile(path(e.name), e.size)
                    }
                }
            }
        }
    }
}

@Composable
internal fun LogScreen(model: ProbeModel, keys: Keys, st: ListState) {
    val context = LocalContext.current
    val lines = model.report.lines().filter { it.isNotBlank() }.ifEmpty { listOf("Nothing yet. Opening a drive starts a new log.") }
    ListPage(model, "Log", model.saveStatus) {
        PadList(keys, st, listOf("Copy the log"), lines.size, { Line(lines[it]) }) { hit ->
            if (hit is Hit.Tool) (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager)
                .setPrimaryClip(ClipData.newPlainText("EMU Assistant log", model.report))
            if (hit is Hit.More) st.focusTools()
        }
    }
}
