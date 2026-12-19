import Utilities from './Utilities'
import PanelGlass from './PanelGlass'
import FolderPanel from './FolderPanel'
import ControlCenter from './ControlCenter'
import Connections from './Connections'
import Hardware from './Hardware'
import useStatus from './useStatus'
import IslandPanel from './IslandPanel'
import './finder.css'

export default function QuickPanel({ shelfPaths, group, deadline, devices: d, call, quickMode, quickOpen, media, hardware, soundPage, hotspot, fromCenter, prefs, activeFolderShortcut, folderPaths = [], folderPreview }) {
  const { power } = useStatus(false, quickMode === 'battery' || quickMode === 'controls')
  const onBack = fromCenter ? () => call('center-page', 'controls') : undefined
  if (!quickOpen) return null
  if (quickMode === 'calendar' || quickMode === 'media') {
    return <IslandPanel quickMode={quickMode} prefs={prefs} media={media} call={call}/>
  }
  const folders = quickMode === 'folders' &&
    <FolderPanel shortcut={activeFolderShortcut} paths={folderPaths} call={call} previewing={folderPreview}/>
  // Keep the drag source and its selection mounted under the preview.
  const utility = folderPreview && shelfPaths ? 'shelf' : quickMode
  if (['shelf', 'power', 'trash', 'group'].includes(utility)) {
    // The tools bundle is already lazy. Commit its requested frame before
    // notifying the host, including the first time a group or shelf opens.
    return <Utilities key={utility + (group?.path || '')} mode={utility} call={call} paths={shelfPaths || []}
      group={group} pack={prefs.dockPack} deadline={deadline}>{folders}</Utilities>
  }
  if (quickMode === 'controls') {
    return <ControlCenter d={d} power={power} hotspot={hotspot} call={call} />
  }
  if (['volume', 'brightness', 'battery'].includes(quickMode)) {
    return <Hardware key={quickMode} mode={quickMode} data={hardware?.[quickMode]} soundPage={soundPage} call={call} d={d} onBack={onBack} />
  }
  return (
    <main className="quick">
      <PanelGlass folders={quickMode === 'folders'}/>
      {folders || <Connections key={quickMode} mode={quickMode} devices={d} call={call}
        onBack={onBack} onClose={() => call('dismiss')} />}
    </main>
  )
}
