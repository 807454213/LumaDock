import { useEffect, useMemo, useState } from 'react'
import { trackStyle } from './clock-status.mjs'

// Keep just this song's tiny image in the bar, including while a brief
// volume/brightness change obscures it. No artwork goes through send().
export function useIslandArt(track, call) {
  const { source, title, artist, album } = track || {}
  const style = useMemo(() => source ? trackStyle(source, title, artist, album) : null,
    [source, title, artist, album])
  const [tile, setTile] = useState(null)
  useEffect(() => {
    setTile(null)
    if (!style) return
    let disposed = false, timer
    const read = async retry => {
      const art = await call('island-cover', { source, title, artist, album }).catch(() => null)
      if (disposed) return
      if (art?.url) setTile({ ...art, key: style.key })
      else if (retry) timer = setTimeout(() => read(false), 1800)
    }
    // Rapid skips only ask the player about the track that settles.
    timer = setTimeout(() => read(true), 120)
    return () => { disposed = true; clearTimeout(timer) }
  }, [style, call, source, title, artist, album])
  if (!style) return null
  return style.key === tile?.key ? { ...style, url: tile.url, tint: tile.tint || style.tint } : style
}

export function Song({ art, title, playing }) {
  return <>
    <span className="clock-art" key={art.key} aria-hidden="true">
      {art.url && <img src={art.url} alt="" draggable={false} onError={e => { e.currentTarget.hidden = true }}/>}
    </span>
    <span className="clock-note-text" key={title}>{title}</span>
    <span className="clock-bars" data-playing={!!playing} aria-hidden="true">
      {art.bars.map((style, index) => <b style={style} key={index}/>)}
    </span>
  </>
}
