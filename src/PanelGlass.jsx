import { GlassCard } from '@/components/liquid-glass/glass-card'

// These two targets open automatically during an OLE drag. Keep them off the
// WebGL startup path, including when the preview overlays a mounted shelf.
export default function PanelGlass({ folders = false, shelf = false }) {
  const shape = folders ? 'rounded-[15px]' : 'rounded-[25px]'
  if ((folders || shelf) && document.documentElement.dataset.compositor === 'webview2') {
    return <div aria-hidden="true" className={'panel-glass file-glass ' + shape}/>
  }
  return <GlassCard className={'panel-glass bg-[#f2f7ff]/95 ' + shape} material="tinted" />
}
