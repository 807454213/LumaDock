import './finder.css'
import './calendar.css'
import { mergeState, reportQuickPaint } from './state.mjs'

const { listen, call } = window.dock
let data, island, preview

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
  island = data = preview = null
}

const unsubscribe = listen(patch => {
  // A preview never becomes part of the interactive panel's state.
  if (patch.primeCalendar) {
    preview = patch
    return island?.prime(patch.cityName)
  }
  const mounted = preview || data?.quickOpen
  preview = null
  data = mergeState(data, patch, 'quick')
  if (!data.quickOpen) {
    if (mounted) island?.render(null)
    data = null
  } else if (island && (data.quickMode === 'calendar' || data.quickMode === 'media')) {
    island.render(data)
    reportQuickPaint(patch, call)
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
