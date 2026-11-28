.pragma library

// Where the keys move in a menu: the rows that can be picked (not separators, not disabled ones)
// in their order, the ends wrapping round. `selectable` is a list of booleans, one a row; the
// result is a row, or -1 when none can be picked.

function step(selectable, current, delta) {
    const count = selectable.length
    if (count === 0)
        return -1
    let row = current
    for (let tried = 0; tried < count; ++tried) {
        row = row < 0 ? (delta > 0 ? 0 : count - 1) : (row + delta + count) % count
        if (selectable[row])
            return row
    }
    return -1
}

function first(selectable) {
    return step(selectable, -1, 1)
}

function last(selectable) {
    return step(selectable, -1, -1)
}
