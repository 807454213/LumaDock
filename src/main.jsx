import React,{useState,useEffect,useRef} from 'react'
import {createRoot} from 'react-dom/client'
import {Settings2,ChevronLeft,ChevronRight} from 'lucide-react'
import {GlassCard} from '@/components/liquid-glass/glass-card'
import Finder,{QuickPanel} from './Finder'
import Settings from './Settings'
import './base.css'
import DockIcon from './icons/DockIcon'
import {IconPack} from './icons/system'

const {call,listen,drop}=window.dock
const kind=location.hash.slice(1)
const themes={ocean:'bg-[#243e5b]',pearl:'bg-[#edf5ff]',ink:'bg-[#181921]'}
function Calendar(){
 const [now,set]=useState(new Date())
 useEffect(()=>{const timer=setInterval(()=>set(new Date()),30000);return()=>clearInterval(timer)},[])
 return <div className="day"><b>星期{'日一二三四五六'[now.getDay()]}</b><span>{now.getDate()}</span></div>
}
function Dock({items,prefs:p,hidden,geo:g}){
 const [over,setOver]=useState(-1),[shown,show]=useState(false),[page,setPage]=useState(0),[jump,bounce]=useState(''),[missing,miss]=useState(false)
 const area=useRef(),timer=useRef(),drag=useRef(),delay=useRef()
 const entries=[...items,...(p.calendar?[{name:'日历',key:'calendar'}]:[]),{name:'Luma 设置',key:'settings'}]
 const current=entries[over],win=current?.wins?.[page],hasPreview=shown&&p.preview&&!!win
 const axis=19+(over+.5)*g.step,offset=Math.min(g.side?115:130,Math.max(0,(g.span-16)/2))
 const anchor=Math.max(offset,Math.min(g.span-offset,axis))
 function leave(){clearTimeout(delay.current);delay.current=setTimeout(()=>{setOver(-1);call('hover',false)},110)}
 function enter(i){clearTimeout(delay.current);call('hover',true);if(i!==over){show(false);setOver(i);setPage(0)}}
 useEffect(()=>{
   if(hidden){setOver(-1);call('hover',false)}
   if(over<0||hidden)return
   const handle=setTimeout(()=>show(true),460)
   return()=>clearTimeout(handle)
 },[over,hidden])
 useEffect(()=>{
   if(!hasPreview)return
   let cancel=false
   miss(false)
   const handle=setTimeout(()=>{
    if(!area.current)return
    const {x,y,width,height}=area.current.getBoundingClientRect()
    call('preview',{hwnd:win.hwnd,rect:[x,y,width,height]}).then(ok=>{if(!cancel)miss(!ok)})
   },50)
   return()=>{cancel=true;clearTimeout(handle);call('unpreview')}
 },[hasPreview,win?.hwnd,g.x,g.y,g.w,g.h,anchor,p.position,g.thick])
 function click(it){
   show(false);call('unpreview')
   if(p.bounce&&!it.wins?.length){clearTimeout(timer.current);bounce(it.path||it.key);timer.current=setTimeout(()=>bounce(''),510)}
   if(it.key)call('system',it.key);else call('open',it.path)
 }
 const tipPosition=g.side?{top:anchor,[p.position]:g.thick+(hasPreview?12:g.size*(p.zoom-1)+14)}:{left:anchor,bottom:g.thick+(hasPreview?12:g.size*(p.zoom-1)+14)}
 return <main className={'shelf '+p.position+' '+p.theme+(hidden?' hidden-dock':'')} style={{'--size':g.size+'px','--step':g.step+'px','--thick':g.thick+'px','--span':g.span+'px'}}
 onMouseLeave={leave} onMouseEnter={()=>clearTimeout(delay.current)}
 onContextMenu={e=>{e.preventDefault();call('menu')}}
 onDragOver={e=>e.preventDefault()} onDrop={e=>{e.preventDefault();if(e.dataTransfer.files.length)drop(Array.from(e.dataTransfer.files))}}>
 <GlassCard material="tinted" style={{opacity:p.dockOpacity/100}} className={'surface rounded-[26px] '+themes[p.theme]}><div className="reflection"/></GlassCard>
 <div className="row">
 {entries.map((it,i)=>{
   const key=it.path||it.key
   const distance=Math.abs(i-over),factor=over<0||!p.motion||hasPreview?0:distance===0?1:distance===1?.36:0
   const scale=1+(p.zoom-1)*factor
   const shift=over<0||!p.motion||hasPreview?0:Math.sign(i-over)*Math.min(1,(distance===1?.57:.73))*g.size*(p.zoom-1)
   const lift=(scale-1)*g.size*.5
   const x=g.side?(p.position==='left'?lift:-lift):shift,y=g.side?shift:-lift
   return <button key={key} aria-label={it.name} className={'slot '+(it.pinned?'fixed-item ':'')+(i===items.length?'split':'')}
    onMouseEnter={()=>enter(i)} onClick={()=>click(it)} onContextMenu={e=>{e.preventDefault();e.stopPropagation();call('menu',it.path)}}
    draggable={!!it.pinned} onDragStart={e=>{drag.current=it.path;e.dataTransfer.setData('text/plain',it.name);e.dataTransfer.effectAllowed='move';show(false)}}
    onDragEnd={()=>{drag.current=null;leave()}} onDragOver={e=>e.preventDefault()} onDrop={e=>{if(drag.current&&it.pinned){e.preventDefault();e.stopPropagation();call('move',[drag.current,it.path]);drag.current=null}}}>
     <div className="glyph" style={{transform:'translate('+x+'px,'+y+'px) scale('+scale+')'}}>
     <div className={jump===key?'art jumping':'art'}>
     <DockIcon item={it} pack={p.dockPack}>{it.key==='calendar'?<Calendar/>:it.key==='settings'?<div className="controls"><Settings2 size="69%"/></div>:null}</DockIcon>
     </div></div>
     {!!it.wins?.length&&<i className="marker"/>}
   </button>
 })}
 </div>
 {current&&!hidden&&<aside className={'hint '+(hasPreview?'preview':'')} style={tipPosition} onMouseEnter={()=>clearTimeout(delay.current)} onMouseLeave={leave}>
 {hasPreview&&<button ref={area} className="shot" onClick={()=>call('toggle',win.hwnd)}>{missing&&'点击切换窗口'}</button>}
 <div className="caption">
 {hasPreview&&current.wins.length>1&&<button onClick={()=>setPage((page+current.wins.length-1)%current.wins.length)}><ChevronLeft size={16}/></button>}
 <span>{hasPreview?win.title:current.name}</span>
 {hasPreview&&current.wins.length>1&&<button onClick={()=>setPage((page+1)%current.wins.length)}><ChevronRight size={16}/></button>}
 </div></aside>}
 </main>
}
function App(){
 const [data,set]=useState()
 useEffect(()=>{listen(set);call('ready')},[])
 if(!data)return null
 const View=kind==='finder'?Finder:kind==='quick'?QuickPanel:kind.startsWith('settings')?Settings:Dock
 return <IconPack.Provider value={data.prefs.devicePack||'original'}><View {...data} call={call}/></IconPack.Provider>
}
createRoot(document.getElementById('root')).render(<App/>)
