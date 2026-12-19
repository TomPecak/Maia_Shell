// The words and icons of the Sound page (the module gives data only)
.pragma library

// Audio.DeviceKind: Speakers, Headphones, Headset, Hdmi, Usb, Bluetooth, Microphone, LineIn, Other
function iconFor(kind) {
    return ["speaker-symbolic", "audio-headphones-symbolic", "audio-headset-symbolic",
            "preferences-desktop-display-randr-symbolic", "audio-card-symbolic", "network-bluetooth-symbolic",
            "audio-input-microphone-symbolic", "audio-card-symbolic", "audio-card-symbolic"][kind] || "audio-card-symbolic"
}

// As GNOME names a device: "Speaker – Raptor Lake-P/U/H cAVS"
function deviceName(name, origin) {
    name = name || ""
    origin = origin || ""
    return origin.length > 0 && origin !== name ? name + " – " + origin : name
}

// 0.7: "70 %"
function percent(volume) {
    return Math.round(volume * 100) + " %"
}

// The icon of a volume: muted, low, medium, high
function volumeIcon(volume, muted) {
    if (muted || volume <= 0)
        return "audio-volume-muted-symbolic"
    if (volume < 0.34)
        return "audio-volume-low-symbolic"
    if (volume < 0.67)
        return "audio-volume-medium-symbolic"
    return "audio-volume-high-symbolic"
}

// A card's profiles as choices, without "off" (turning the card off is not a sound setting)
function profileChoices(profiles) {
    return (profiles || []).filter(p => p.name !== "off" && p.available).map(p => ({ text: p.description, value: p.name }))
}
