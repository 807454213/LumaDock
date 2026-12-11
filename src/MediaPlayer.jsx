import { useEffect, useState } from 'react'
import { Music2, Pause, Play, SkipBack, SkipForward } from 'lucide-react'

export default function MediaPlayer({ media = {}, size, moving, call }) {
  const [failed, setFailed] = useState(false)
  useEffect(() => { setFailed(false) }, [media.source, media.title, media.playing])
  const title = media.title || (media.source ? '当前媒体' : media.error ? '媒体暂不可用' : '暂无播放')
  const track = [title, media.artist].filter(Boolean).join(' · ')
  const toggle = media.playing ? 'pause' : 'play'
  const buttons = [
    ['previous', '上一首', SkipBack],
    [toggle, media.playing ? '暂停' : '播放', media.playing ? Pause : Play],
    ['next', '下一首', SkipForward],
  ]

  async function control(action) {
    try { setFailed(!await call('media', { action, source: media.source })) }
    catch { setFailed(true) }
  }

  return <div role="group" aria-label="简易播放器" data-action="media" data-moving={moving || undefined}
    className="bar-player" onContextMenu={e => { e.preventDefault(); call('settings-link', 'media') }}>
    <div className="bar-track" title={track + ' · 拖动调整位置'}>
      <Music2 size={size} aria-hidden="true" />
      <span>{failed ? '操作未完成' : track}</span>
    </div>
    {media.source && buttons.map(([action, label, Icon]) =>
      <button key={label} type="button" aria-label={label} title={label} disabled={media.busy || !media[action]}
        onClick={() => control(action)}><Icon size={size} /></button>
    )}
  </div>
}
