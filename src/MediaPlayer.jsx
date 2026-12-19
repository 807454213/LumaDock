import { Transport, useFailure } from './MediaControls'
import { playIconClick } from './icon-click'
import { Cover, Progress } from './MediaTimeline'
import { Music2, X } from 'lucide-react'

function titleOf(media) {
  return media.title || (media.source ? '当前媒体' : media.error ? '媒体暂不可用' : '暂无播放')
}

const statuses = { Playing:'正在播放', Paused:'已暂停', Stopped:'已停止', Changing:'正在切换', Opened:'已就绪' }

export function MediaDetails({ media = {}, clickMotion, call }) {
  const [failed, setFailed] = useFailure(media)
  const source = media.source?.split(/[\\/]/).pop()?.replace(/\.exe$/i, '')
  const trackKey = JSON.stringify([media.source, media.title, media.artist, media.album])
  return <section className="panel-content media-details" aria-label="播放详情">
    <header className="quick-heading"><Music2 size={17}/><h1>播放详情</h1>
      <button type="button" aria-label="关闭" onClick={event => {
        playIconClick(event.currentTarget, clickMotion)
        call('dismiss')
      }}><X size={16}/></button>
    </header>
    <div className="media-song">
      {media.source && <Cover key={trackKey} media={media} call={call}/>}
      <div><h2>{titleOf(media)}</h2>{media.artist && <p>{media.artist}</p>}</div>
    </div>
    {media.source && <>
      <dl>
        {media.album && <><dt>专辑</dt><dd>{media.album}</dd></>}
        <dt>来源</dt><dd title={media.source}>{source}</dd>
      </dl>
      <Progress key={trackKey} media={media} call={call}/>
      <div className="media-actions">
        <span role="status">{failed ? '操作未完成' : statuses[media.status]}</span>
        <Transport media={media} size={17} call={call} clickMotion={clickMotion} onResult={setFailed}/>
      </div>
    </>}
  </section>
}
