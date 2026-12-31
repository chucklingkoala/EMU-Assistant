package com.chucklingkoala.emuassistant

import android.graphics.Color.TRANSPARENT
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp

class MainActivity : ComponentActivity() {
    private val model by viewModels<ProbeModel>()
    private val keys = Keys()

    override fun onResume() {
        super.onResume()
        model.refresh()
        if (!model.busy) model.checkSetup()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.dark(TRANSPARENT), SystemBarStyle.dark(TRANSPARENT))
        setContent { HandheldTheme { Handheld(model, keys) { moveTaskToBack(true) } } }
    }

    // The screens have their own cursor, like on Windows, so the controller never depends on
    // what Android gave the focus to. Sticks arrive here as arrow keys.
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val back = event.keyCode == KeyEvent.KEYCODE_BUTTON_B || event.keyCode == KeyEvent.KEYCODE_ESCAPE
        val press = pressOf(event.keyCode)
        if (!back && press == null) return super.dispatchKeyEvent(event)
        if (event.action == KeyEvent.ACTION_DOWN) {
            if (back) { if (event.repeatCount == 0) onBackPressedDispatcher.onBackPressed() }
            else if (press != null && (event.repeatCount == 0 || press != Press.SELECT && press != Press.MORE)) keys.handler?.invoke(press)
        }
        return true
    }
}

internal fun pressOf(code: Int): Press? = when (code) {
    KeyEvent.KEYCODE_DPAD_UP -> Press.UP
    KeyEvent.KEYCODE_DPAD_DOWN -> Press.DOWN
    KeyEvent.KEYCODE_DPAD_LEFT -> Press.LEFT
    KeyEvent.KEYCODE_DPAD_RIGHT -> Press.RIGHT
    KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_PAGE_UP -> Press.PAGE_UP
    KeyEvent.KEYCODE_BUTTON_R1, KeyEvent.KEYCODE_PAGE_DOWN -> Press.PAGE_DOWN
    KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_SPACE -> Press.SELECT
    KeyEvent.KEYCODE_BUTTON_X -> Press.MORE
    else -> null
}

@Composable
private fun Handheld(model: ProbeModel, keys: Keys, leave: () -> Unit) {
    var asked by rememberSaveable { mutableStateOf(Slot.ROMS.name) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) {
        if (it != null) model.chooseDestination(it, Slot.valueOf(asked))
    }
    val pick: PickFolder = { slot ->
        asked = slot.name
        picker.launch(model.initialFolder(slot))
    }
    val flow = model.flow
    val screen = flow.screen
    val browsing = screen == Screen.BROWSE && model.folder.isNotEmpty()
    BackHandler {
        when {
            // the drive stays open while the app is in the background
            screen == Screen.HOME -> leave()
            browsing -> model.browse(model.folder.substringBeforeLast('/', ""))
            else -> flow.back()
        }
    }
    // A screen timeout can interrupt a long transfer. Release the screen as soon as copying ends.
    val view = LocalView.current
    DisposableEffect(view, model.copying) {
        view.keepScreenOn = model.copying
        onDispose { view.keepScreenOn = false }
    }
    // where each list was, for the way back
    val lists = remember { mutableMapOf<String, ListState>() }
    val list = lists.getOrPut(if (screen == Screen.GAMES) "games ${model.console?.path}" else screen.name) { ListState() }
    val folders = remember { mutableMapOf<String, ListState>() }
    Column(Modifier.fillMaxSize().background(Look.BASE).safeDrawingPadding().padding(horizontal = 14.dp)) {
        Top(model)
        Box(Modifier.weight(1f).fillMaxWidth()) {
            key(screen) {
                when (screen) {
                    Screen.HOME -> HomeScreen(model, keys, pick)
                    Screen.GET -> GetScreen(model, keys, pick)
                    Screen.WORKING -> WorkingScreen(model, keys)
                    Screen.DONE -> DoneScreen(model, keys)
                    Screen.EXCLUSIVE -> ExclusiveScreen(model, keys)
                    Screen.DETAILS -> DetailsScreen(model, keys, list)
                    Screen.CONSOLES -> ConsolesScreen(model, keys, list)
                    Screen.GAMES -> GamesScreen(model, keys, list)
                    Screen.MORE -> MoreScreen(model, keys, list)
                    Screen.FOLDERS -> FoldersScreen(model, keys, list, pick)
                    Screen.EMULATORS -> EmulatorScreen(model, keys, list)
                    Screen.BROWSE -> BrowseScreen(model, keys, folders)
                    Screen.LOG -> LogScreen(model, keys, list)
                }
            }
        }
        Hints(screen)
    }
}
