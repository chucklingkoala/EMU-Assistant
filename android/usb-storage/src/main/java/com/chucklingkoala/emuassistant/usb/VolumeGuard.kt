package com.chucklingkoala.emuassistant.usb

// Android 10 does not reliably associate a StorageVolume with a USB interface.
// Exempt only the selected local card observed before any USB storage was attached.
internal fun knownCard(uuid: String?, selected: String?, mountedBeforeUsb: Set<String>) =
    uuid != null && uuid.equals(selected, true) && uuid in mountedBeforeUsb

internal fun canDetach(states: List<String>) = states.all {
    it in setOf("unmounted", "unmountable", "removed", "bad_removal")
}
