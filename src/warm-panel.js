import './finder.css'
import './calendar.css'
import { calendarStamp, afterCalendarPaint } from './calendar-preview.mjs'
import { mergeState, reportQuickPaint } from './state.mjs'

const { listen, call } = window.dock
let data, island, preview, readyPreview

// All IPC, including weather queries, still comes from this sandboxed window.
// The owner supplies only the island renderer and never holds panel state.
window.attachIsland = mount => {
  delete window.attachIsland
  island = mount(document.getElementById('root'), call)
  if (preview) island.prime(preview.cityName)
}

function release() {
  delete window.attachIsland
  unsubscribe()
  island?.dispose()
  island = data = preview = readyPreview = null
}

const unsubscribe = listen(patch => {
  // A preview never becomes part of the interactive panel's state.
  if (patch.primeCalendar) {
    preview = patch
    readyPreview = null
    island?.prime(patch.cityName)
    if (patch.primeId && island) {
      afterCalendarPaint(window, patch.cityName, () => preview === patch, stamp => {
        // Only an inert, already painted calendar can be exposed early.
        // An old interactive page (including a browsed date) is never reused.
        readyPreview = { stamp, primeId: patch.primeId }
        if (patch.idlePrime) call('prime-finished', patch.primeId)
      })
    }
    return
  }
  const mounted = preview || data?.quickOpen
  const prepared = readyPreview
  readyPreview = preview = null
  data = mergeState(data, patch, 'quick')
  if (!data.quickOpen) {
    if (mounted) island?.render(null)
    data = null
  } else if (island && (data.quickMode === 'calendar' || data.quickMode === 'media')) {
    island.render(data)
    if (data.quickMode === 'calendar' && patch.quickFrame && prepared &&
        prepared.stamp === calendarStamp(window, data.prefs.weatherCity?.name)) {
      call('quick-painted', { frame: patch.quickFrame, primeId: prepared.primeId }).then(ok => {
        if (!ok) reportQuickPaint(patch, call)
      })
    } else reportQuickPaint(patch, call)
  } else {
    // The regular window takes over for tools or an early click. Its ready
    // message gets the current state, even if the user closed it mid-import.
    window.removeEventListener('pagehide', release)
    release()
    import('./main.jsx')
  }
})
window.addEventListener('pagehide', release, { once: true })
call('warm-ready')
