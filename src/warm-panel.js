import './finder.css'
import './calendar.css'
import { mergeState } from './state.mjs'

const { listen, call } = window.dock
let data, island

// All IPC, including weather queries, still comes from this sandboxed window.
// The owner supplies only the island renderer and never holds panel state.
window.attachIsland = mount => {
  delete window.attachIsland
  island = mount(document.getElementById('root'), call)
}

function release() {
  delete window.attachIsland
  unsubscribe()
  island?.dispose()
  island = data = null
}

const unsubscribe = listen(patch => {
  // A preview never becomes part of the interactive panel's state.
  if (patch.primeCalendar) return island?.prime(patch.cityName)
  data = mergeState(data, patch, 'quick')
  if (!data.quickOpen) {
    island?.render(null) // release all previous props on the close IPC turn
  } else if (island && (data.quickMode === 'calendar' || data.quickMode === 'media')) {
    island.render(data)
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
