// The QML side of the GUI tests (run.py): commands from a file, reports on stderr ("TEST {…}"),
// frame times, a search of the item tree (ids of the tested files are private to them)
.pragma library

function findAll(item, predicate, out) {
    out = out || []
    if (!item)
        return out
    if (predicate(item))
        out.push(item)
    const kids = item.children || []
    for (let i = 0; i < kids.length; ++i)
        findAll(kids[i], predicate, out)
    // A Flickable's content
    if (item.contentItem && item.contentItem !== item && kids.indexOf(item.contentItem) < 0)
        findAll(item.contentItem, predicate, out)
    return out
}

function geometry(item, root) {
    const p = item.mapToItem(root, 0, 0)
    return { x: p.x, y: p.y, width: item.width, height: item.height }
}

// Frame times in ms: how many, the average, the 95th percentile, the longest, how many longer
// than 28 ms (a frame missed at 60 Hz: one takes 16.7 ms, a missed one about 33; under 28 is the
// jitter of the headless compositor) and which ones are over 20 ms
function stats(times) {
    if (times.length === 0)
        return { frames: 0, avg: 0, p95: 0, max: 0, missed: 0, slow: [] }
    const sorted = times.slice().sort((a, b) => a - b)
    const sum = times.reduce((a, b) => a + b, 0)
    return {
        frames: times.length,
        avg: +(sum / times.length).toFixed(2),
        p95: +sorted[Math.floor(sorted.length * 0.95)].toFixed(2),
        max: +sorted[sorted.length - 1].toFixed(2),
        missed: times.filter(t => t > 28).length,
        slow: times.map((t, i) => [i, +t.toFixed(1)]).filter(p => p[1] > 20)
    }
}

function readCommand(url) {
    const xhr = new XMLHttpRequest()
    xhr.open("GET", url, false)
    xhr.send()
    return xhr.responseText.trim()
}

// "<n> <action> <argument>": a new one when n grows
function poll(url, last, run) {
    const parts = readCommand(url).split(" ")
    const n = parseInt(parts[0])
    if (!(n > last))
        return last
    run(n, parts[1], parts.slice(2).join(" "))
    return n
}
