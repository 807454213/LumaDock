import { lazy, Suspense } from 'react'
import { GlassCard } from '@/components/liquid-glass/glass-card'
import { MediaDetails } from './MediaPlayer'
import FolderPanel from './FolderPanel'
import CalendarPanel from './CalendarPanel'
import ControlCenter from './ControlCenter'
import './finder.css'
import Connections from './Connections'
import Hardware from './Hardware'
import useStatus from './useStatus'

const Utilities = lazy(() => import('./Utilities'))

export default function QuickPanel({ shelfPaths, group, deadline, devices: d, call, quickMode, quickOpen, media, hardware, soundPage, hotspot, fromCenter, prefs, activeFolderShortcut, folderPaths = [] }) {
  const { now, power } = useStatus()
  const onBack = fromCenter ? () => call('center-page', 'controls') : undefined
  if (!quickOpen) return null
  if (['shelf', 'power', 'trash', 'group'].includes(quickMode)) {
    return <Suspense fallback={null}>
      <Utilities key={quickMode + (group?.path || '')} mode={quickMode} call={call} paths={shelfPaths || []}
        group={group} pack={prefs.dockPack} deadline={deadline} />
    </Suspense>
  }
  if (quickMode === 'controls') {
    return <ControlCenter d={d} power={power} hotspot={hotspot} call={call} />
  }
  if (['volume', 'brightness', 'battery'].includes(quickMode)) {
    return <Hardware key={quickMode} mode={quickMode} data={hardware?.[quickMode]} soundPage={soundPage} call={call} d={d} onBack={onBack} />
  }
  const calendar = quickMode === 'calendar'
  return (
    <main className={'quick' + (calendar ? ' calendar-panel' : '')}>
      <GlassCard className={`panel-glass bg-[#f2f7ff]/95 ${quickMode === 'folders' ? 'rounded-[15px]' : 'rounded-[25px]'}`} material="tinted" />
      {quickMode === 'media' ? <MediaDetails clickMotion={prefs.clickMotion} media={media} call={call}/> : quickMode === 'folders' ? <FolderPanel shortcut={activeFolderShortcut} paths={folderPaths} call={call}/> : calendar ? <CalendarPanel now={now} city={prefs.weatherCity} call={call}/> : <Connections key={quickMode} mode={quickMode} devices={d} call={call}
        onBack={onBack} onClose={() => call('dismiss')} />}
    </main>
  )
}
