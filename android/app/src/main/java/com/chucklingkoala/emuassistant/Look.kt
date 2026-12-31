package com.chucklingkoala.emuassistant

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** The colours of shared/design/handheld.json, which the Windows app has too. A test compares them. */
internal object Look {
    val BASE = Color(0xFF1A1C28)
    val DEEP = Color(0xFF12131C)
    val FAINT = Color(0xFF202333)
    val WIDGET = Color(0xFF262A3D)
    val ACTIVE = Color(0xFF3A4060)
    val PURPLE = Color(0xFF8B5CF6)
    val BLUE = Color(0xFF5B8DEF)
    val ACCENT = Color(0xFF3DDBE8)
    val TEXT = Color(0xFFD8DCEC)
    val WARN = Color(0xFFF5B942)
    val BAD = Color(0xFFF0616D)
    val GOOD = Color(0xFF4ADE80)
    val USED = Color(0xFF6A708C)
    val GRAY = Color(0xFFA0A0A0)
    val ROUND = RoundedCornerShape(5.dp)
    /** Lines in a list: high enough for a thumb. */
    val ROW = 40.dp
}

private val ubuntu = FontFamily(Font(R.font.ubuntu_light))

@Composable
internal fun HandheldTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = darkColorScheme(primary = Look.ACCENT, background = Look.BASE, surface = Look.BASE,
        onSurface = Look.TEXT, onBackground = Look.TEXT)) {
        CompositionLocalProvider(LocalTextStyle provides TextStyle(fontFamily = ubuntu, color = Look.TEXT), content = content)
    }
}

@Composable
internal fun Say(text: String, color: Color = Look.TEXT, size: Int = 15, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) =
    Text(text, modifier, color = color, fontSize = size.sp, lineHeight = (size * 1.25f).sp, maxLines = lines, overflow = TextOverflow.Ellipsis)

@Composable
internal fun Spinner() = CircularProgressIndicator(Modifier.size(18.dp), color = Look.ACCENT, strokeWidth = 2.dp)

/** The open screen gets the buttons of the controller here. */
internal class Keys {
    var handler: ((Press) -> Unit)? = null
}

@Composable
private fun Listen(keys: Keys, handler: (Press) -> Unit) {
    val latest by rememberUpdatedState(handler)
    DisposableEffect(keys) {
        val mine: (Press) -> Unit = { latest(it) }
        keys.handler = mine
        onDispose { if (keys.handler === mine) keys.handler = null }
    }
}

// ---------- screens with large buttons ----------

@OptIn(ExperimentalFoundationApi::class)
internal class Spot {
    var place by mutableStateOf<Box4?>(null)
    var enabled by mutableStateOf(false)
    var click: () -> Unit = {}
    val view = BringIntoViewRequester()
}

/** The buttons of a screen. The first one that can be pressed is selected until another one is. */
internal class Pad {
    val spots = mutableStateListOf<Spot>()
    var at by mutableStateOf<Spot?>(null)
    private fun ready() = spots.filter { it.enabled && it.place != null }.sortedWith(compareBy({ it.place!!.top }, { it.place!!.left }))
    val current by derivedStateOf { at?.takeIf { it in spots && it.enabled } ?: ready().firstOrNull() }

    @OptIn(ExperimentalFoundationApi::class)
    fun press(p: Press, scope: CoroutineScope) {
        val now = current ?: return
        if (p == Press.SELECT) return now.click()
        val all = ready()
        val to = all[beside(all.map { it.place!! }, all.indexOf(now).coerceAtLeast(0), p)]
        at = to
        scope.launch { to.view.bringIntoView() }
    }
}

private val LocalPad = staticCompositionLocalOf<Pad> { error("No button page") }

/** [more]: what the X button does. */
@Composable
internal fun ButtonPage(keys: Keys, more: () -> Unit = {}, content: @Composable ColumnScope.() -> Unit) {
    val pad = remember { Pad() }
    val scope = rememberCoroutineScope()
    Listen(keys) { if (it == Press.MORE) more() else pad.press(it, scope) }
    CompositionLocalProvider(LocalPad provides pad) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Arrangement.spacedBy(7.dp), content = content)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Key(enabled: Boolean, onClick: () -> Unit, modifier: Modifier, tick: Boolean? = null, content: @Composable BoxScope.() -> Unit) {
    val pad = LocalPad.current
    val spot = remember { Spot() }
    SideEffect {
        spot.enabled = enabled
        spot.click = onClick
    }
    DisposableEffect(pad) {
        pad.spots += spot
        onDispose { pad.spots -= spot }
    }
    val selected = pad.current === spot
    Box(modifier.bringIntoViewRequester(spot.view)
        .onGloballyPositioned {
            val p = it.positionInRoot()
            spot.place = Box4(p.x, p.y, p.x + it.size.width, p.y + it.size.height)
        }
        .alpha(if (enabled) 1f else 0.45f).clip(Look.ROUND)
        .background(if (selected) Look.ACTIVE else Look.WIDGET)
        .border(if (selected) 3.dp else 0.dp, if (selected) Look.ACCENT else Color.Transparent, Look.ROUND)
        .focusProperties { canFocus = false }
        .clickable(enabled, role = if (tick == null) Role.Button else Role.Checkbox) { pad.at = spot; onClick() }
        .semantics { this.selected = selected; if (tick != null) toggleableState = androidx.compose.ui.state.ToggleableState(tick) }
        .padding(horizontal = 12.dp, vertical = 5.dp), Alignment.Center, content = content)
}

@Composable
internal fun Big(title: String, sub: String = "", enabled: Boolean = true, onClick: () -> Unit) =
    Key(enabled, onClick, Modifier.fillMaxWidth().heightIn(min = 62.dp)) {
        Column(Modifier.fillMaxWidth()) {
            Say(title, Color.White, 20)
            if (sub.isNotEmpty()) Say(sub, Look.ACCENT, 14)
        }
    }

@Composable
internal fun Small(title: String, enabled: Boolean = true, onClick: () -> Unit) =
    Key(enabled, onClick, Modifier.widthIn(min = 120.dp).height(44.dp)) { Say(title, size = 16) }

@Composable
internal fun Tick(on: Boolean, title: String, onClick: () -> Unit) =
    Key(true, onClick, Modifier.height(44.dp), tick = on) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TickBox(on)
            Say(title, size = 16, modifier = Modifier.padding(start = 10.dp))
        }
    }

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun Side(content: @Composable () -> Unit) =
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) { content() }

// ---------- lists ----------

@Composable
private fun TickBox(on: Boolean) = Canvas(Modifier.size(18.dp)) {
    val round = CornerRadius(3.dp.toPx())
    drawRoundRect(if (on) Look.PURPLE else Look.DEEP, cornerRadius = round)
    drawRoundRect(if (on) Look.ACCENT else Look.GRAY, cornerRadius = round, style = Stroke(1.dp.toPx()))
    if (on) drawPath(Path().apply {
        moveTo(size.width * 0.22f, size.height * 0.52f)
        lineTo(size.width * 0.43f, size.height * 0.73f)
        lineTo(size.width * 0.8f, size.height * 0.28f)
    }, Color.White, style = Stroke(2.5.dp.toPx()))
}

/** One line of a list. */
internal class Line(val title: String, val note: String = "", val color: Color = Look.TEXT, val noteColor: Color = Look.GRAY,
                    val tick: Boolean? = null, val head: Boolean = false,
                    /** Touch gets an arrow at the end for what X and right do. */
                    val opens: Boolean = false)

internal fun head(title: String) = Line(title, color = Look.ACCENT, head = true)

internal sealed interface Hit {
    data class Tool(val at: Int) : Hit
    data class Row(val at: Int) : Hit
    data class Left(val at: Int) : Hit
    data class Right(val at: Int) : Hit
    /** X */
    data class More(val at: Int) : Hit
}

internal class ListState {
    var at by mutableStateOf(Cursor())
    val lazy = LazyListState()
    /** Changes when the cursor has to be brought into view. */
    var show by mutableIntStateOf(0)
        private set
    fun jump(row: Int) { at = Cursor(row); show++ }
    fun follow() { show++ }
    fun focusTools() { at = at.copy(tool = 0) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun ColumnScope.PadList(keys: Keys, st: ListState, tools: List<String>, n: Int, line: (Int) -> Line, hit: (Hit) -> Unit) {
    val head = { r: Int -> line(r).head }
    val at = st.at.fix(n, tools.size, head)
    Listen(keys) { p ->
        val now = st.at.fix(n, tools.size, head)
        when (p) {
            Press.SELECT -> if (now.tool != null) hit(Hit.Tool(now.tool)) else if (n > 0) hit(Hit.Row(now.row))
            Press.MORE -> if (n > 0) {
                // back from the buttons to the row
                if (now.tool != null) st.jump(now.row) else hit(Hit.More(now.row))
            }
            else -> {
                val fits = st.lazy.layoutInfo.let { i -> i.visibleItemsInfo.firstOrNull()?.let { (i.viewportEndOffset - i.viewportStartOffset) / it.size } ?: 8 }
                val to = now.go(p, n, tools.size, fits - 1, head)
                if (to != null) { st.at = to; st.follow() }
                else if (n > 0) hit(if (p == Press.LEFT) Hit.Left(now.row) else Hit.Right(now.row))
            }
        }
    }
    LaunchedEffect(st.show) {
        val info = st.lazy.layoutInfo
        val size = info.visibleItemsInfo.firstOrNull()?.size ?: return@LaunchedEffect
        val height = info.viewportEndOffset - info.viewportStartOffset
        val top = st.lazy.firstVisibleItemIndex * size + st.lazy.firstVisibleItemScrollOffset
        // with a row to spare, so that a title above it shows too
        val want = maxOf(minOf(top, (st.at.row - 1) * size), (st.at.row + 2) * size - height).coerceIn(0, maxOf(n * size - height, 0))
        if (want != top) st.lazy.scrollToItem(want / size, want % size)
    }
    if (tools.isNotEmpty()) FlowRow(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
        tools.forEachIndexed { i, label ->
            val on = at.tool == i
            Box(Modifier.heightIn(min = 36.dp).clip(Look.ROUND).background(if (on) Look.ACTIVE else Look.WIDGET)
                .border(if (on) 3.dp else 0.dp, if (on) Look.ACCENT else Color.Transparent, Look.ROUND)
                .focusProperties { canFocus = false }.clickable(role = Role.Button) { hit(Hit.Tool(i)) }
                .padding(horizontal = 12.dp), Alignment.Center) { Say(label) }
        }
    }
    LazyColumn(Modifier.fillMaxWidth().weight(1f), st.lazy) {
        items(n) { r -> DrawLine(line(r), at.tool == null && at.row == r, r, { st.at = Cursor(r); hit(Hit.Row(r)) }, { st.at = Cursor(r); hit(Hit.More(r)) }) }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun DrawLine(line: Line, cursor: Boolean, n: Int, tap: () -> Unit, more: () -> Unit) {
    var m = Modifier.fillMaxWidth().height(Look.ROW)
    if (cursor) m = m.padding(2.dp).background(Look.ACTIVE, Look.ROUND).border(2.dp, Look.ACCENT, Look.ROUND)
    else if (n % 2 == 1 && !line.head) m = m.background(Look.FAINT)
    if (!line.head) m = m.focusProperties { canFocus = false }
        .combinedClickable(role = if (line.tick != null) Role.Checkbox else null, onLongClick = more, onClick = tap)
        .semantics { selected = cursor; line.tick?.let { toggleableState = androidx.compose.ui.state.ToggleableState(it) } }
    Row(m.padding(horizontal = if (cursor) 8.dp else 10.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        line.tick?.let { TickBox(it) }
        Say(line.title, line.color, if (line.head) 15 else 16, Modifier.weight(1f), lines = 1)
        if (line.note.isNotEmpty()) Say(line.note, line.noteColor, 14, Modifier.widthIn(max = 420.dp), lines = 1)
        if (line.opens) Box(Modifier.width(44.dp).fillMaxHeight().focusProperties { canFocus = false }
            .clickable(onClickLabel = "Open") { more() }, Alignment.Center) { Say("›", Look.ACCENT, 20) }
    }
}

@Composable
internal fun Heading(title: String, right: String = "") = Row(Modifier.padding(bottom = 5.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
    Say(title, Color.White, 20, Modifier.weight(1f), lines = 1)
    Say(right, Look.ACCENT, 14, lines = 1)
}

/** How full the destination is, what is added to it, and what is left then. */
@Composable
internal fun SpaceBar(title: String, space: Space, add: Long, gone: Long, estimate: Boolean, modifier: Modifier = Modifier) {
    val used = (space.total - space.free).coerceAtLeast(0)
    val rest = (used - gone).coerceAtLeast(0)
    val after = rest + add
    val over = after > space.total
    Column(modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
        Canvas(Modifier.fillMaxWidth().height(12.dp).clip(RoundedCornerShape(4.dp))) {
            fun x(bytes: Long) = size.width * (bytes.toDouble() / space.total).coerceIn(0.0, 1.0).toFloat()
            drawRect(Look.DEEP)
            drawRect(Look.USED, size = Size(x(used), size.height))
            // a small addition still shows
            if (gone > 0) minOf(x(rest), x(used) - 3.dp.toPx()).let {
                drawRect(Look.WARN, Offset(it, 0f), Size(x(used) - it, size.height))
            }
            if (add > 0) minOf(x(rest), x(after) - 3.dp.toPx()).let {
                drawRect(if (over) Look.BAD else Look.ACCENT, Offset(it, 0f), Size(x(after) - it, size.height))
            }
            drawRoundRect(Look.ACTIVE, cornerRadius = CornerRadius(4.dp.toPx()), style = Stroke(1.dp.toPx()))
        }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Say("$title   ${formatBytes(space.free)} free of ${formatBytes(space.total)}", size = 13, lines = 1)
            val about = if (estimate) "about " else ""
            if (over) Say("$about${formatBytes(after - space.total)} too much", Look.BAD, 13, lines = 1)
            else if (add + gone > 0) Say(about + listOfNotNull(if (add > 0) "${formatBytes(add)} to copy" else null, if (gone > 0) "${formatBytes(gone)} to remove" else null,
                "${formatBytes(space.total - after)} free after").joinToString(), if (add > 0) Look.ACCENT else Look.WARN, 13, lines = 1)
        }
    }
}

/** Below a list, for touch. The controller has the B button for it. */
@Composable
internal fun FootButton(title: String, onClick: () -> Unit) = Box(Modifier.widthIn(min = 90.dp).height(40.dp).clip(Look.ROUND).background(Look.WIDGET)
    .focusProperties { canFocus = false }.clickable(role = Role.Button, onClick = onClick), Alignment.Center) { Say(title, size = 16) }
