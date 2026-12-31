package com.chucklingkoala.emuassistant.usb

internal fun mirrorPath(raw: String): String? {
    val source = raw.replace('\\', '/').trimEnd('/')
    val relative = when {
        source.startsWith("//") -> "UNC/" + source.drop(2)
        source.length >= 3 && source[0].isLetter() && source.startsWith(":/", 1) -> source.drop(3)
        else -> return null
    }
    return relative.takeIf { path -> path.split('/').all {
        it.isNotEmpty() && it != "." && it != ".." && ':' !in it && it.none(Char::isISOControl)
    } }
}
