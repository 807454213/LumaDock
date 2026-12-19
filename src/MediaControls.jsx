import { useEffect, useState } from 'react'
import { playIconClick } from './icon-click'
import { Pause, Play, SkipBack, SkipForward } from 'lucide-react'

export function Transport({ media, size, call, clickMotion, onResult }) {
  const buttons = [
    ['previous', '上一首', SkipBack],
    media.playing ? ['pause', '暂停', Pause] : ['play', '播放', Play],
    ['next', '下一首', SkipForward],
  ]
  async function control(action) {
    try { onResult(!await call('media', { action, source: media.source })) }
    catch { onResult(true) }
  }
  return buttons.map(([action, label, Icon]) =>
    <button key={action === 'pause' ? 'play' : action} type="button" aria-label={label} title={label}
      data-primary={action === 'play' || action === 'pause' || undefined}
      disabled={media.busy || !media[action]} onClick={event => {
        playIconClick(event.currentTarget, clickMotion)
        control(action)
      }}><span data-click-glyph=""><Icon size={size}/></span></button>
  )
}

export function useFailure(media) {
  const [failed, setFailed] = useState(false)
  useEffect(() => { setFailed(false) }, [media.source, media.title, media.playing])
  return [failed, setFailed]
}
