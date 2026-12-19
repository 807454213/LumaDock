import { createRoot } from 'react-dom/client'
import { flushSync } from 'react-dom'
import CalendarPanel from './CalendarPanel'
import { MediaDetails } from './MediaPlayer'
import useStatus from './useStatus'

// The clock and its music detail share the Dock's React runtime. The
// standalone quick window uses the same views after opening another tool.
export default function IslandPanel({ quickMode, media, prefs, call, owner }) {
  if (quickMode === 'media') {
    return <main className="quick music-panel">
      <MediaDetails media={media} clickMotion={prefs.clickMotion} call={call}/>
    </main>
  }
  return <Calendar city={prefs.weatherCity} call={call} owner={owner}/>
}

function Calendar({ owner, city, call }) {
  const { now } = useStatus(false, false, owner)
  return <main className="quick calendar-panel"><CalendarPanel now={now} city={city} call={call}/></main>
}

export function mountIsland(node, call) {
  const root = createRoot(node)
  const owner = node.ownerDocument
  // Prime text layout and the date picker once without city data or readers.
  function prime(cityName) {
    flushSync(() => root.render(<main className="quick calendar-panel" inert>
      <CalendarPanel now={new Date()} city={cityName ? { name: cityName } : null}/>
    </main>))
  }
  prime()
  void node.offsetHeight
  flushSync(() => root.render(null))
  return {
    prime,
    render(data) {
      flushSync(() => root.render(data ? <IslandPanel {...data} call={call} owner={owner}/> : null))
    },
    dispose() { root.unmount() },
  }
}
