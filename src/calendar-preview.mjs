// A parked WebView2 may receive its first message before the resize event.
// Accept the preview only after two frame callbacks at a stable, usable size.
export function calendarStamp(page, city, day = new Date().toDateString()) {
  return JSON.stringify([day, city || '', page.innerWidth, page.innerHeight, page.devicePixelRatio])
}

export function afterCalendarPaint(page, city, current, ready) {
  const day = new Date().toDateString()
  let previous, remaining = 4
  function frame() {
    if (!current()) return
    const stamp = calendarStamp(page, city, day)
    if (page.innerWidth > 1 && page.innerHeight > 1 && stamp === previous) {
      ready(stamp)
      return
    }
    previous = stamp
    if (--remaining) page.requestAnimationFrame(frame)
  }
  page.requestAnimationFrame(frame)
}
