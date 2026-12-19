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
  return <main className="quick calendar-panel" inert={!call}>
    <CalendarPanel now={now} city={city} call={call}/>
  </main>
}

export function mountIsland(node, call) {
  const root = createRoot(node)
  const owner = node.ownerDocument
  // Mount the grid on hover only. Giving the same tree its IPC callback
  // activates it without replacing the date picker or its 42 day buttons.
  let day
  function prime(cityName) {
    day = new Date().toDateString()
    const weatherCity = cityName ? { name: cityName } : null
    flushSync(() => root.render(<IslandPanel quickMode="calendar" prefs={{ weatherCity }} owner={owner}/>))
  }
  return {
    prime,
    render(data) {
      // A preview held across midnight must start on the new day.
      if (data && day && day !== new Date().toDateString()) flushSync(() => root.render(null))
      day = null
      flushSync(() => root.render(data ? <IslandPanel {...data} call={call} owner={owner}/> : null))
    },
    dispose() { root.unmount() },
  }
}
