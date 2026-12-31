package com.chucklingkoala.emuassistant.usb

import android.hardware.usb.*
import android.os.storage.StorageManager
import java.util.Locale

private fun UsbDevice.storage() = (0 until interfaceCount).map { getInterface(it) }
    .filter { it.interfaceClass == UsbConstants.USB_CLASS_MASS_STORAGE }

private fun UsbInterface.bulkOnly() = interfaceSubclass == 6 && interfaceProtocol == 0x50

fun UsbDevice.isStorage() = storage().isNotEmpty()

fun UsbDevice.transport(): String = when {
    storage().any { it.bulkOnly() } -> "SCSI Bulk-Only"
    storage().any { it.interfaceProtocol == 0x62 } -> "UAS only · unsupported"
    else -> "Unsupported mass storage protocol"
}

fun UsbDevice.label(): String = "%s · %04X:%04X · #%d".format(
    productName ?: "USB storage", vendorId, productId, deviceId
)

class InterfaceBusy : IllegalStateException("Interface busy. No driver was detached.")

suspend fun probe(manager: UsbManager, device: UsbDevice, exclusive: StorageManager? = null,
                  card: String?, mountedBeforeUsb: Set<String>,
                  browse: suspend (NtfsVolume) -> Unit, log: (String) -> Unit) {
    check(manager.hasPermission(device)) { "No USB permission. Reconnect and try again." }
    device.storage().forEach {
        log("Interface ${it.id} · alt ${it.alternateSetting} · subclass %02X · protocol %02X"
            .format(it.interfaceSubclass, it.interfaceProtocol))
    }
    val iface = device.storage().firstOrNull { it.bulkOnly() }
        ?: error("This probe requires a SCSI Bulk-Only interface. Try a compatible USB bridge.")
    val endpoints = (0 until iface.endpointCount).map { iface.getEndpoint(it) }
        .filter { it.type == UsbConstants.USB_ENDPOINT_XFER_BULK }
    val input = endpoints.firstOrNull { it.direction == UsbConstants.USB_DIR_IN }
        ?: error("Missing bulk input endpoint.")
    val output = endpoints.firstOrNull { it.direction == UsbConstants.USB_DIR_OUT }
        ?: error("Missing bulk output endpoint.")
    val connection = manager.openDevice(device) ?: error("Cannot open the device. Check USB access.")
    try {
        if (!connection.claimInterface(iface, false)) {
            if (exclusive == null) throw InterfaceBusy()
            val states = exclusive.storageVolumes.filter { !it.isPrimary || it.isRemovable }
                .filterNot { it.state == "mounted" && knownCard(it.uuid, card, mountedBeforeUsb) }
                .map { it.state }
            log("Secondary volumes: " + states.joinToString().ifEmpty { "none reported" })
            check(canDetach(states)) {
                "A removable or secondary volume may be in use. Safely eject it before retrying."
            }
            check(manager.deviceList[device.deviceName]?.deviceId == device.deviceId && manager.hasPermission(device)) {
                "Device changed. Refresh and select the drive again."
            }
            log("Requesting exclusive access for this read")
            check(connection.claimInterface(iface, true)) {
                "Exclusive access failed. Close other USB apps and reconnect the drive."
            }
        }
        try {
            log("Claimed interface ${iface.id} · LUN 0")
            if (iface.alternateSetting != 0 || device.storage().count { it.id == iface.id } > 1) {
                check(connection.setInterface(iface)) { "Cannot select Bulk-Only interface." }
                log("Selected Bulk-Only alternate setting ${iface.alternateSetting}")
            }
            val disk = BulkDisk(object : BulkPipe {
                override fun sendCommand(packet: ByteArray) {
                    if (connection.bulkTransfer(output, packet, packet.size, 4000) != packet.size) {
                        throw TransferFailed("The drive did not take a command. Check the cable and power, then plug it in again.")
                    }
                }
                override fun receive(buffer: ByteArray) =
                    receiveInParts(buffer) { offset, length -> connection.bulkTransfer(input, buffer, offset, length, 4000) }
                override fun recover() {
                    log("USB transfer failed · resetting the connection to the drive")
                    // Bulk-Only Mass Storage Reset. Selecting the interface then clears both endpoints on both sides.
                    check(connection.controlTransfer(0x21, 0xff, 0, iface.id, null, 0, 4000) >= 0 && connection.setInterface(iface)) {
                        "The connection to the drive was lost. Plug it in again."
                    }
                }
            })
            log(String.format(Locale.ROOT, "%.2f GiB · %d bytes/sector · %d sectors",
                disk.sectors * disk.blockSize / 1073741824.0, disk.blockSize, disk.sectors))
            val partitions = mutableListOf<Partition>()
            disk.inspect(partitions, log)
            if (partitions.isNotEmpty()) {
                if (partitions.size > 1) log("Opening the first NTFS partition")
                browse(NtfsVolume(disk, partitions.first()))
            }
        } finally {
            connection.releaseInterface(iface)
        }
    } finally {
        connection.close()
    }
}
