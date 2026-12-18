import React,{useState,useEffect,useRef} from 'react'
import {Mic,MicOff,ChevronRight} from 'lucide-react'
import {AudioLines,Check,Headphones,Speaker,Monitor,Sun,Laptop,Volume2,VolumeX,BatteryCharging,BatteryFull,Gauge,Leaf,RefreshCw,X,ChevronLeft} from './icons/system'
import {GlassCard} from '@/components/liquid-glass/glass-card'
import {GlassTabs} from '@/components/liquid-glass/glass-tabs'
import {RangeSlider} from '@/components/liquid-glass/controls/RangeSlider'
import {Switch} from '@/components/liquid-glass/controls/Switch'
import './hardware.css'

const names={volume:'声音',brightness:'显示器亮度',battery:'电池与电源'}
export function Meter({label,value,icon:Icon,write,disabled=false,action,title,link}){
 const [draft,setDraft]=useState(null)
 const expiry=useRef()
 useEffect(()=>()=>clearTimeout(expiry.current),[])
 function change(next){
   if(disabled||value==null)return
   clearTimeout(expiry.current)
   setDraft(next)
   write(next)
   expiry.current=setTimeout(()=>setDraft(null),1000)
 }
 const shown=draft??value
 return <div className="hw-meter">
  <div className="hw-title"><button type="button" disabled={!action} title={title} onClick={action}><Icon size={17}/><span>{label}</span>{link&&<em>{link}<ChevronRight size={13}/></em>}</button>
   <output>{shown==null?'无法读取':shown+'%'}</output></div>
  {value!=null&&!disabled&&<RangeSlider size="sm" color="#2676ed" theme="light" label="" name={label} min={0} max={100} step={1} value={shown} showValue={false} onChange={change}/>}
 </div>
}
function InputLevel({id,muted,call}){
 const surface=useRef(null)
 const [failed,setFailed]=useState(false)
 useEffect(()=>{
   const canvas=surface.current
   const scale=window.devicePixelRatio
   canvas.width=Math.round(120*scale)
   canvas.height=Math.round(18*scale)
   const ctx=canvas.getContext('2d')
   const color=getComputedStyle(canvas).color
   ctx.scale(scale,scale)
   ctx.font='600 12px "Segoe UI", sans-serif'
   ctx.textBaseline='middle'
   let alive=true,unavailable=false
   // Keep the changing pixels in one small surface without animating the glass panel.
   function display(level){
     if(!alive)return
     if(unavailable!==(level===null)){
       unavailable=level===null
       setFailed(unavailable)
     }
     if(level===null)return
     ctx.clearRect(0,0,120,18)
     ctx.fillStyle='#dce6f4'
     ctx.beginPath()
     ctx.roundRect(0,6,80,6,3)
     ctx.fill()
     ctx.fillStyle=color
     if(level>0){
       ctx.beginPath()
       ctx.roundRect(0,6,level*0.8,6,3)
       ctx.fill()
     }
     ctx.fillText(level===undefined?'—':level+'%',85,9)
     if(level!==undefined)canvas.setAttribute('aria-valuenow',level)
   }
   display(muted?0:undefined)
   if(muted)return
   const unsubscribe=window.dock.onInputLevel(id,display)
   async function renew(){
     if(!await call('watch-input',id).catch(()=>false))display(null)
   }
   renew()
   const timer=setInterval(renew,1000)
   return()=>{alive=false;clearInterval(timer);unsubscribe()}
 },[id,muted,call])
 const unavailable=!muted&&failed
 const tooltip=unavailable?'请检查 Windows 麦克风权限和设备连接':'麦克风实时输入电平'
 return <span className="hw-input-volume" data-muted={!!muted} title={tooltip}>
  · {muted?'已静音':unavailable?'电平不可用':'实时'}
  <canvas hidden={unavailable} ref={surface} role="meter" aria-label="实时输入电平" aria-valuemin="0" aria-valuemax="100"/>
 </span>
}
function toggleMute(call,item){
 if(item) return call('hardware',{mode:'volume',action:'mute-input',id:item.id,value:!item.muted})
}
function AudioDevices({items=[],error,input=false,call}){
 const [target,select]=useState(null)
 const [notice,setNotice]=useState(null)
 const list=useRef(null)
 const active=items.find(i=>i.active)?.id
 const label=input?'录音设备':'播放设备'
 const role=input?'默认输入':'默认输出'
 const problem=error||notice
 useEffect(()=>{if(list.current)list.current.scrollTop=0},[active,problem])
 useEffect(()=>{
   if(!target)return
   // A successful background refresh can follow a failed switch almost immediately.
   if(error)setNotice(error)
   if(error||active===target||!items.some(i=>i.id===target))select(null)
 },[items,active,error,target])
 useEffect(()=>{if(!notice)return;const t=setTimeout(()=>setNotice(null),4000);return()=>clearTimeout(t)},[notice])
 useEffect(()=>{if(!target)return;const t=setTimeout(()=>select(null),9000);return()=>clearTimeout(t)},[target])
 async function choose(id){
   setNotice(null)
   select(id)
   const action=input?'select-input':'select'
   if(!await call('hardware',{mode:'volume',action,id}))select(null)
 }
 return <>
  <div className="hw-caption"><b>{label}</b>{input&&active?<span>再点当前麦克风可切换静音</span>:items.length>1&&<span>点击切换{role}</span>}</div>
  <div className="hw-card hw-devices" ref={list} role="group" aria-label={label} aria-busy={!!target}>
    {problem&&<p className="problem" role="alert">{problem}</p>}
    {items.map(item=>{
      const Icon=input?(item.muted?MicOff:Mic):/耳机|head(set|phone)|buds|airpods/i.test(item.name)?Headphones:/HDMI|显示器|Display Audio/i.test(item.name)?Monitor:Speaker
      return <button className={input?'hw-input':'hw-output'} key={item.id} disabled={(!input&&item.active)||!!target} aria-pressed={item.active}
       data-muted={input&&item.active&&item.muted||undefined}
       title={input&&item.active?(item.muted?'取消麦克风静音':'麦克风静音'):undefined}
       onClick={()=>input&&item.active?toggleMute(call,item):choose(item.id)}>
       <i><Icon size={18}/></i>
       <span title={item.name}>{item.name}
         {(item.active||item.playing||target===item.id)&&<small>
          {target===item.id?'正在切换…':item.active?role:''}
          {input&&item.active&&<InputLevel key={String(!!item.muted)} id={item.id} muted={item.muted} call={call}/>}
          {item.playing&&<><AudioLines size={14}/>正在播放</>}
         </small>}
       </span>
       {item.active&&<Check size={17}/>}
      </button>
    })}
    {!items.length&&!problem&&<p>{input?'未检测到麦克风，请连接后刷新':'未检测到可用的播放设备'}</p>}
  </div>
 </>
}
const soundPages=[
 {value:'output',label:'声音输出',icon:<Volume2 size={16}/>},
 {value:'input',label:'麦克风输入',icon:<Mic size={16}/>},
]
const appNames={cloudmusic:'网易云音乐',weixin:'微信',wechat:'微信',steam:'Steam',steamwebhelper:'Steam 网页',msedge:'Microsoft Edge',chrome:'Google Chrome',qqmusic:'QQ 音乐'}
function Mixer({data,call,d}){
 const set=(action,id,value)=>call('hardware',{mode:'volume',action,id,value})
 return <>
   <div className="hw-card">
     <Meter label={d.muted?'总输出已静音':'总输出'} icon={d.muted?VolumeX:Volume2} value={d.volume}
       title="切换输出静音" action={()=>call('device',{key:'muted',value:!d.muted})}
       write={value=>call('device',{key:'volume',value})}/>
   </div>
   <div className="hw-mixer">
     {data.mixerError&&<p className="problem">{data.mixerError}</p>}
     {!data.sessions?.length&&!data.mixerError&&<p>{data.sessions?'暂无音频应用，开始播放后会在这里显示':'正在读取应用音量…'}</p>}
     {data.sessions?.map(app=><div className="hw-card" key={app.id} data-active={app.active}>
       <Meter label={appNames[app.name.toLowerCase()]||app.name} icon={app.muted?VolumeX:Volume2} value={app.value}
         action={()=>set('app-mute',app.id,!app.muted)} title={app.muted?'取消应用静音':'应用静音'}
         write={value=>set('app-volume',app.id,value)}/>
     </div>)}
   </div>
 </>
}
function Sound({data,call,d,soundPage}){
 if(soundPage==='mixer')return <Mixer data={data} d={d} call={call}/>
 const input=soundPage==='input'
 return <>
  <div className="sound-switch" onClickCapture={e=>{
    if(input&&e.target.closest('[role=radio][aria-checked=true]'))toggleMute(call,data.inputs?.find(item=>item.active))
  }}>
  <GlassTabs className="hw-sound-tabs w-full shrink-0" aria-label="声音设备类型" options={soundPages}
   value={soundPage} onValueChange={page=>call('sound-page',page)} highlightClassName="bg-white"/>
  </div>
  {!input&&<div className="hw-card"><Meter label={d.muted?'输出已静音':'输出音量'} value={d.volume} icon={d.muted?VolumeX:Volume2}
   action={()=>call('sound-page','mixer')} title="独立应用音量" link="应用音量" write={value=>call('device',{key:'volume',value})}/></div>}
  <AudioDevices key={soundPage} input={input} items={input?data.inputs:data.items}
   error={input?data.inputError:data.error} call={call}/>
 </>
}
function Displays({data,call}){
 return <div className="hw-screens">
  {data.items?.map(item=><section className="hw-card" key={item.id}>
    <div className="hw-screen-type"><span>{item.internal?'内置显示器':'外接显示器'}{item.primary?' · 主屏':''}</span>
     <em>{item.method||'未提供控制接口'}</em></div>
    <Meter icon={item.internal?Laptop:Monitor} label={item.name} value={item.value} disabled={!item.writable}
     write={value=>call('hardware',{mode:'brightness',action:'set',id:item.id,value})}/>
    {(!item.writable||item.value==null)&&<p>{item.internal?'内屏当前无法调节，请确认屏幕已启用。':'请在显示器菜单中开启 DDC/CI，再点刷新。'}</p>}
   </section>)}
   {!data.items?.length&&!data.error&&<p>当前没有可用的显示器</p>}
 </div>
}
function Power({data,d,call}){
 const Icon=data.ac?BatteryCharging:BatteryFull
 const Saving=data.saver||/节能|续航|效率/.test(data.mode)
 const Mode=Saving?Leaf:Gauge
 const plans=Object.entries(data.plans||{})
 const [pending,wait]=useState(null)
 useEffect(()=>{
   if(!pending)return
   if(data.error||String(data[pending.key])===pending.id){wait(null);return}
   const t=setTimeout(()=>wait(null),2500)
   return ()=>clearTimeout(t)
 },[pending,data.error,data.profile,data.threshold,data.schemeId])
 function set(action,id){
   if(pending)return
   const key={mode:'profile',scheme:'schemeId',threshold:'threshold'}[action]
   if(String(data[key])===id)return
   wait({key,id})
   call('hardware',{mode:'battery',action,id})
 }
 const thresholds=[...new Set([0,10,20,30,40,50,60,70,80,90,100,data.threshold])].filter(n=>n!=null).sort((a,b)=>a-b)
 return <>
  <section className="hw-power">
    <div><Icon size={28}/><strong>{data.percent==null?'—':data.percent+'%'}</strong>
    <span>{data.ac==null?'电源状态未知':data.ac?'已接通电源':'电池供电'}</span></div>
    <div className="hw-charge"><i style={{width:(data.percent??0)+'%'}}/></div>
  </section>
  <section className="hw-card hw-details">
    <div title={data.source}><span>当前工作模式</span><b><Mode size={16}/>{data.mode||'无法读取'}</b></div>
    <div className="power-modes" role="group" aria-label="工作模式">
     {Object.entries({efficiency:'最佳能效',balanced:'平衡',performance:'最佳性能'}).map(([id,label])=>
       <button type="button" key={id} data-power-mode={id} aria-pressed={data.profile===id} disabled={!data.profile||!!data.saver||!!pending}
         onClick={()=>set('mode',id)}>{label}</button>)}
    </div>
    {(!data.profile||data.saver)&&<p>{data.saver?'节电模式下暂不可切换工作模式。':'当前计划未提供工作模式切换。'}</p>}
    <div><span>电源计划</span>
     <select aria-label="电源计划" data-power-plan value={data.schemeId||''} disabled={plans.length<2||!!pending} onChange={e=>set('scheme',e.target.value)}>
      {!plans.length&&<option value={data.schemeId||''}>{data.scheme||'无法读取'}</option>}
      {plans.map(([id,name])=><option key={id} value={id}>{name}{plans.length===1?'（仅此一项）':''}</option>)}
     </select>
    </div>
    <div><span>节电模式</span><b>{data.saver==null?'未知':data.saver?'已开启':data.ac?'接电时关闭':'已关闭'}</b></div>
    <div><span>电池供电时自动节电</span>
     <select aria-label="自动节电" data-power-threshold value={data.threshold??''} disabled={data.threshold==null||!!pending} onChange={e=>set('threshold',e.target.value)}>
      {data.threshold==null?<option value="">不可用</option>:thresholds.map(n=><option key={n} value={n}>{n===100?'始终':n===0?'从不':n+'% 以下'}</option>)}
     </select>
    </div>
    {!data.ac&&data.minutes>0&&<div><span>预计剩余</span><b>{Math.floor(data.minutes/60)} 小时 {data.minutes%60} 分钟</b></div>}
  </section>
  <section className="mini-switches"><Switch label="保持屏幕常亮" checked={!!d.awake} onChange={value=>call('device',{key:'awake',value})} name="keep-awake" theme="light" size="sm" labelSide="left"/></section>
 </>
}
export default function Hardware({mode,data,call,d,onBack,soundPage}){
 const mixer=mode==='volume'&&soundPage==='mixer'
 if(mixer)onBack=()=>call('sound-page','output')
 const View={volume:Sound,brightness:Displays,battery:Power}[mode]
 return <main className="quick">
  <GlassCard className="panel-glass rounded-[25px] bg-[#f2f7ff]/95" material="tinted"/>
  <div className="panel-content hw" data-panel={mode}>
   <div className="quick-heading">{onBack&&<button className="center-back" aria-label={mixer?'返回声音输出':'返回控制中心'} onClick={onBack}><ChevronLeft size={17}/></button>}<h1>{mixer?'独立应用音量':names[mode]}</h1>
    <button aria-label="刷新" onClick={()=>call('hardware',{mode,action:'list'})}><RefreshCw size={15}/></button>
    <button aria-label="关闭" onClick={()=>call('dismiss')}><X size={17}/></button>
   </div>
   {mode!=='volume'&&data?.error&&<p className="problem" role="alert">{data.error}</p>}
   {data?<View data={data} d={d} call={call} soundPage={soundPage}/>:<p className="hw-loading">正在读取…</p>}
  </div>
 </main>
}
