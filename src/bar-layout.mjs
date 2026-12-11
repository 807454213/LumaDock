export function moveBarItem(layout, id, side, index) {
  const next = {
    ...layout,
    left: layout.left.filter(key => key !== id),
    right: layout.right.filter(key => key !== id),
  }
  next[side].splice(index, 0, id)
  return next
}
