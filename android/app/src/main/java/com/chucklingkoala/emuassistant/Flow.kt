package com.chucklingkoala.emuassistant

import androidx.compose.runtime.*
import kotlin.math.abs

// What the handheld screens do, without drawing them. The rules are those of the Windows app's
// src/ui/handheld.rs; shared/design/handheld.md describes them for both.

internal enum class Screen(val list: Boolean = false) {
    HOME, GET, WORKING, DONE, EXCLUSIVE,
    DETAILS(true), CONSOLES(true), GAMES(true), MORE(true), FOLDERS(true), EMULATORS(true), BROWSE(true), LOG(true)
}

/** How a copy ended. */
internal sealed interface Outcome {
    data class Good(val text: String, val title: String = "Your games are ready") : Outcome
    /** The games are copied, but something that belongs to them is not. */
    data class Partly(val text: String, val why: List<String>) : Outcome
    data object Stopped : Outcome
    data class Bad(val why: List<String>) : Outcome
}

internal class Flow {
    var screen by mutableStateOf(Screen.HOME)
        private set
    /** Asking whether to stop the copy. */
    var askStop by mutableStateOf(false)
    var outcome by mutableStateOf<Outcome?>(null)
        private set
    private val below = mutableListOf<Screen>()

    fun open(s: Screen) {
        if (s == screen) return
        below += screen
        screen = s
        askStop = false
    }

    fun home() {
        below.clear()
        screen = Screen.HOME
        askStop = false
    }

    fun working() {
        home()
        outcome = null
        open(Screen.WORKING)
    }

    fun finished(o: Outcome) {
        home()
        outcome = o
        open(Screen.DONE)
    }

    /** The B button. */
    fun back() {
        // a copy is never stopped by one press
        if (screen == Screen.WORKING) askStop = !askStop
        else screen = below.removeLastOrNull() ?: Screen.HOME
    }
}

/** What a button of the controller does. */
internal enum class Press { UP, DOWN, LEFT, RIGHT, PAGE_UP, PAGE_DOWN, SELECT, MORE }

/** Where the selection is: on a row, or on one of the buttons above the list. */
internal data class Cursor(val row: Int = 0, val tool: Int? = null) {
    /** Keeps the cursor on something that exists: rows come and go. [head]: rows that are only titles. */
    fun fix(rows: Int, tools: Int, head: (Int) -> Boolean): Cursor {
        val r = row.coerceIn(0, maxOf(rows - 1, 0))
        val real = (r until rows).firstOrNull { !head(it) } ?: (r - 1 downTo 0).firstOrNull { it < rows && !head(it) }
        val t = if (real != null) tool else tool ?: 0
        return Cursor(real ?: r, if (tools > 0) t?.coerceAtMost(tools - 1) else null)
    }

    /** Null when that is something for the row: left or right on it. */
    fun go(p: Press, rows: Int, tools: Int, page: Int, head: (Int) -> Boolean): Cursor? {
        fun up(from: Int) = (minOf(from, rows) - 1 downTo 0).firstOrNull { !head(it) }
        fun down(from: Int) = (from until rows).firstOrNull { !head(it) }
        val step = maxOf(page, 1)
        if (tool != null) return when (p) {
            Press.LEFT -> copy(tool = maxOf(tool - 1, 0))
            Press.RIGHT -> copy(tool = minOf(tool + 1, maxOf(tools - 1, 0)))
            Press.DOWN, Press.PAGE_DOWN -> if (down(0) != null) copy(tool = null) else this
            else -> this
        }
        return when (p) {
            Press.UP -> up(row)?.let { Cursor(it) } ?: if (tools > 0) copy(tool = 0) else this
            Press.DOWN -> Cursor(down(row + 1) ?: row)
            Press.PAGE_UP -> {
                val to = maxOf(row - step, 0)
                val r = up(to + 1) ?: down(to) ?: row
                Cursor(r, if (r == row && tools > 0) 0 else null)
            }
            Press.PAGE_DOWN -> {
                val to = minOf(row + step, maxOf(rows - 1, 0))
                Cursor(down(to) ?: up(to) ?: row)
            }
            else -> null
        }
    }
}

internal data class Box4(val left: Float, val top: Float, val right: Float, val bottom: Float)

/**
 * The button next to [at]: in its row, or in the nearest row above or below it the one that starts
 * closest. The same one when there is none.
 */
internal fun beside(all: List<Box4>, at: Int, p: Press): Int {
    val me = all[at]
    val middle = (me.top + me.bottom) / 2
    fun row(b: Box4) = middle in b.top..b.bottom
    fun side(b: Box4) = abs(b.left - me.left)
    fun near(fits: (Box4) -> Boolean, far: (Box4) -> Float) = all.indices.filter { fits(all[it]) }
        .minWithOrNull(compareBy({ far(all[it]) }, { side(all[it]) })) ?: at
    return when (p) {
        Press.LEFT -> near({ row(it) && it.left < me.left }, ::side)
        Press.RIGHT -> near({ row(it) && it.left > me.left }, ::side)
        Press.UP -> near({ !row(it) && it.top < me.top }) { me.top - it.top }
        Press.DOWN -> near({ !row(it) && it.top > me.top }) { it.top - me.top }
        else -> at
    }
}
