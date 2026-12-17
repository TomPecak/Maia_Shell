// The words of the Displays page (the module gives numbers only)
.pragma library

// As GNOME names them: "Dell 27″", "Built-in display"; the model when the size is unknown
function displayName(builtIn, make, model, diagonal, name) {
    // A row being taken away (a model reset) has no data
    make = make || ""
    model = model || ""
    name = name || ""
    if (builtIn)
        return qsTr("Built-in display")
    // "Dell Inc." is "Dell"
    const vendor = make.replace(/[,.]?\s+(Inc|Corp|Corporation|Co|Ltd|Limited|GmbH|AG|S\.A)\.?$/i, "").trim()
    if (vendor.length > 0 && diagonal > 0)
        return vendor + " " + Math.round(diagonal) + "″"
    const text = [vendor, model].filter(s => s.length > 0).join(" ")
    return text.length > 0 ? text : name
}

function gcd(a, b) {
    return b === 0 ? a : gcd(b, a % b)
}

// "3840 × 2160 (16∶9)"
function resolution(width, height) {
    const g = gcd(width, height)
    let w = width / g, h = height / g
    // 16:10 comes out as 8:5
    if (w === 8 && h === 5) {
        w = 16
        h = 10
    }
    const ratio = (w <= 32 && h <= 32) ? " (" + w + "∶" + h + ")" : ""
    return width + " × " + height + ratio
}

// 59997 mHz: "60.00 Hz"
function refresh(mHz) {
    return (mHz / 1000).toFixed(2) + " Hz"
}

// A row of the list of displays: "Primary · 3840 × 2160 · 60 Hz", "Off"
function status(on, primary, width, height, mHz) {
    if (!on)
        return qsTr("Off")
    const parts = [width + " × " + height, Math.round(mHz / 1000) + " Hz"]
    if (primary)
        parts.unshift(qsTr("Primary"))
    return parts.join(" · ")
}

// 1.25: "125 %"
function scale(value) {
    return Math.round(value * 100) + " %"
}

function orientations() {
    return [
        { text: qsTr("Landscape"), value: 0 },
        { text: qsTr("Portrait Right"), value: 1 },
        { text: qsTr("Landscape (flipped)"), value: 2 },
        { text: qsTr("Portrait Left"), value: 3 }
    ]
}
