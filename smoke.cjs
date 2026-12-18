const fs=require('fs'),path=require('path')
const sleep=ms=>new Promise(r=>setTimeout(r,ms))
module.exports=async({app,dock,topbar,getTopbar,preferences,getSettings,getQuick,change,host,devices,tested,connections})=>{
 const dir=path.join(process.cwd(),'checks')
 fs.mkdirSync(dir,{recursive:true})
 const results={}
 async function take(w,name){
   const img=await Promise.race([w.webContents.capturePage(undefined,{stayHidden:true,stayAwake:true}),sleep(7000).then(()=>{throw Error('截图超时 '+name)})])
   fs.writeFileSync(path.join(dir,name+'.png'),img.toPNG())
   results[name]=await w.webContents.executeJavaScript(`({content:document.body.innerText.slice(0,120),buttons:document.querySelectorAll('button').length,glass:document.querySelectorAll('[data-glass-ready]').length,size:[innerWidth,innerHeight]})`)
 }
 try{
   preferences()
   await sleep(4200)
   // Render the real feedback envelope off-line without changing the host's volume.
   const audioBar=topbar.webContents
   await audioBar.executeJavaScript(`window.realAudioContext = window.AudioContext; window.AudioContext = class extends OfflineAudioContext {
     async close() {}
     constructor() { super(1, 9600, 48000); window.testTone = this }
   }; void 0`)
   audioBar.send('volume-feedback', 50)
   await sleep(200)
   results.volumeTone=await audioBar.executeJavaScript(`(async()=>{
     const buffer=await window.testTone.startRendering()
     const samples=buffer.getChannelData(0).map(Math.abs)
     window.AudioContext = window.realAudioContext
     delete window.realAudioContext
     delete window.testTone
     return {peak:Math.max(...samples),tail:Math.max(...samples.slice(6000))}
   })()`)
   if(results.volumeTone.peak<0.1||results.volumeTone.peak>0.15||results.volumeTone.tail!==0)throw Error('音量提示音波形异常')
   const settings=getSettings(),sc=settings.webContents
   const tab=name=>sc.executeJavaScript("Array.from(document.querySelectorAll('header button, header [role=radio], header [role=tab]')).find(b=>b.textContent.trim()==='"+name+"')?.click()")
   const pick=pack=>sc.executeJavaScript("document.querySelector('[data-pack="+pack+"]')?.click()")
   await tab('图标');await sleep(450)
   results.iconCount=await sc.executeJavaScript("document.querySelectorAll('.pack-choice').length")
   if(results.iconCount!==10)throw Error('图标预设数量错误')
   change({showRunning:false})
   const signatures=[]
   for(const [device,appPack] of [['tabler','aurora'],['solid','porcelain'],['fluent','mono'],['duotone','night']]){
     await pick(device);await pick(appPack);await sleep(300)
     const prefs=JSON.parse(fs.readFileSync(path.join(app.getPath('userData'),'dock.json'),'utf8')).prefs
     const count=await dock.webContents.executeJavaScript("document.querySelectorAll('.slot .tile-"+appPack+"').length")
     const shape=await topbar.webContents.executeJavaScript("document.querySelector('[data-action=volume] svg').innerHTML")
     if(prefs.devicePack!==device||prefs.dockPack!==appPack||count<6)throw Error('图标未同步 '+device+' '+appPack)
     signatures.push(shape)
     await take(dock,'icons-'+appPack)
   }
   results.brands=await sc.executeJavaScript("document.querySelectorAll('.app-packs .pack-choice[data-pack=night] [data-brand]').length")
   if(results.brands!==6)throw Error('个人入口品牌图标缺失')
   results.distinctPacks=new Set(signatures).size
   if(results.distinctPacks!==4)throw Error('顶部栏未同步')
   await take(settings,'icon-library')
   await take(topbar,'icons-top')
   await tab('外观');await sleep(400);await take(settings,'icon-appearance')
   await tab('图标');await sleep(250);await sc.executeJavaScript("document.querySelector('.pack-reset').click()");await sleep(300)
   const defaults=JSON.parse(fs.readFileSync(path.join(app.getPath('userData'),'dock.json'),'utf8')).prefs
   results.iconReset=defaults.dockPack==='original'&&defaults.devicePack==='original'
   if(!results.iconReset)throw Error('恢复原图标失败')
   await tab('顶部栏');await sleep(1100)
   await take(settings,'bar-layout')
   const layout=()=>JSON.parse(fs.readFileSync(path.join(app.getPath('userData'),'dock.json'),'utf8')).prefs.barLayout
   const barOrder=()=>topbar.webContents.executeJavaScript("[...document.querySelectorAll('.finder nav')].map(n=>[...n.querySelectorAll('[data-action]')].map(b=>b.dataset.action))")
   const barClick=async selector=>{
     await sc.executeJavaScript("document.querySelector("+JSON.stringify(selector)+").click()")
     await sleep(300)
   }
   const original=require('./bar-layout.json')
   const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b)
   const matches=async()=>same(await barOrder(),[layout().left,layout().right].map(keys=>keys.filter(k=>!layout().hidden.includes(k)&&!(k==='calendar'&&savedPrefs().centerClock))))
   const savedPrefs=()=>JSON.parse(fs.readFileSync(path.join(app.getPath('userData'),'dock.json'),'utf8')).prefs
   const barStyle=require('./bar-style.json')
   async function selectClock(selector,value){
     await sc.executeJavaScript("(()=>{const el=document.querySelector('"+selector+"');el.value='"+value+"';el.dispatchEvent(new Event('change',{bubbles:true}))})()")
     await sleep(250)
   }
   if(savedPrefs().centerClock)await barClick('[data-clock=centerClock] [role=switch]')
   const clockHint=await sc.executeJavaScript("document.querySelector('.clock-status-hint')?.innerText")
   if(!clockHint?.includes('居中')||await sc.executeJavaScript("document.querySelector('[data-clock=clockStatus] [role=switch]').getAttribute('aria-checked')==='true'"))throw Error('旧版非居中时钟提示异常')
   await take(settings,'clock-disabled')
   const clockText=()=>topbar.webContents.executeJavaScript("document.querySelector('[data-action=calendar]').textContent")
   await selectClock('[data-date-format]','iso')
   await selectClock('[data-time-format]','12')
   await barClick('[data-clock=showWeekday] [role=switch]')
   await barClick('[data-clock=showSeconds] [role=switch]')
   const clock=await clockText()
   if(!/^[0-9]{4}-[0-9]{2}-[0-9]{2}(上午|下午) [0-9]{1,2}:[0-9]{2}:[0-9]{2}$/.test(clock))throw Error('日期时间未同步 '+clock)
   await sleep(1100)
   if(clock===await clockText())throw Error('秒钟没有更新')
   await barClick('[data-clock=centerClock] [role=switch]')
   const clockPlacement=()=>topbar.webContents.executeJavaScript("(()=>{const c=document.querySelector('[data-action=calendar]').getBoundingClientRect();const [l,r]=[...document.querySelectorAll('.finder nav')].map(n=>n.getBoundingClientRect());return {center:Math.abs(c.left+c.width/2-innerWidth/2)<1,clear:l.right<=c.left&&r.left>=c.right}})()")
   results.centerClock=await clockPlacement()
   if(!results.centerClock.center||!results.centerClock.clear||!savedPrefs().centerClock)throw Error('时钟未居中')
   await sleep(500);await take(settings,'clock-format')
   await take(topbar,'centered')
   const clockState=()=>topbar.webContents.executeJavaScript("(()=>{const n=document.querySelector('.clock-shell');return n&&{kind:n.dataset.kind,width:n.offsetWidth,glass:!!n.querySelector('[data-glass-host]'),time:!!n.querySelector('time')}})()")
   const idleClock=await clockState()
   if(!idleClock?.glass||!idleClock.time)throw Error('动态时钟未加载')
   await topbar.webContents.executeJavaScript("window.dock.call('shelf-drop',['C:/Demo/设计方案.pdf'])")
   await sleep(550)
   const expandedClock=await clockState()
   if(expandedClock?.kind!=='shelf'||expandedClock.width<=idleClock.width||!expandedClock.time||!(await clockPlacement()).center)throw Error('动态状态未展开')
   await take(topbar,'clock-status')
   for(let n=0;n<35&&(await clockState())?.kind!=='idle';n++)await sleep(100)
   if((await clockState())?.width!==idleClock.width)throw Error('动态状态未收起')
   await barClick('[data-clock=clockStatus] [role=switch]')
   if(await clockState()||!savedPrefs().centerClock||!(await clockPlacement()).center)throw Error('关闭动态状态异常')
   await barClick('[data-clock=clockStatus] [role=switch]')
   if(!(await clockState())?.glass)throw Error('重新启用动态状态失败')
   results.clockStatus={idle:idleClock.width,expanded:expandedClock.width}
   await barClick('[data-item=calendar] [role=switch]')
   if(await topbar.webContents.executeJavaScript("!!document.querySelector('[data-action=calendar]')"))throw Error('居中时钟未隐藏')
   await barClick('[data-item=calendar] [role=switch]')
   if(!(await clockPlacement()).center)throw Error('时钟恢复失败')
   await barClick('[data-clock=centerClock] [role=switch]')
   if(!await matches()||savedPrefs().centerClock)throw Error('时钟未回到原位')
   const plainCalendar=()=>topbar.webContents.executeJavaScript("document.querySelector('[data-action=calendar]').click()")
   await plainCalendar()
   await sleep(650)
   if(!await topbar.webContents.executeJavaScript("!!document.querySelector('[data-action=calendar][aria-pressed=true]')"))throw Error('普通时钟未显示选中状态')
   await plainCalendar()
   await sleep(220)
   if(!await topbar.webContents.executeJavaScript("!!document.querySelector('[data-action=calendar][aria-pressed=false]')"))throw Error('普通时钟收起后仍被选中')
   results.clockUpgrade=true
   await selectClock('[data-date-format]','none')
   if(!/^(上午|下午)/.test(await clockText())||savedPrefs().dateFormat!=='none'||!savedPrefs().showSeconds)throw Error('隐藏日期失败')
   results.clock=true
   await barClick('[data-reset-bar]')
   for(const key of ['barIconSize','barGap']){
     const point=await sc.executeJavaScript("(()=>{const r=document.querySelector('[data-range="+key+"] canvas').parentElement.getBoundingClientRect();return {x:Math.round(r.x+r.width*.81),y:Math.round(r.y+r.height/2)}})()")
     for(const type of ['mouseMove','mouseDown','mouseUp']){
       sc.sendInputEvent({type,...point,button:'left',clickCount:1})
       await sleep(100)
     }
     await sleep(150)
     if(savedPrefs()[key]===barStyle[key])throw Error('滑块未同步 '+key)
   }
   const size=await topbar.webContents.executeJavaScript("document.querySelector('[data-action=wifi] svg').getBoundingClientRect().width")
   const gap=await topbar.webContents.executeJavaScript("document.querySelector('[data-action=wifi] svg').getBoundingClientRect().left-document.querySelector('[data-action=bluetooth] svg').getBoundingClientRect().right")
   if(size!==savedPrefs().barIconSize||gap!==savedPrefs().barGap)throw Error('图标尺寸或间距渲染异常 '+size+' '+gap)
   const pct=()=>topbar.webContents.executeJavaScript("['brightness','volume','battery'].map(k=>!!document.querySelector('[data-action='+k+'] span'))")
   const baseline=await pct()
   for(const [index,id] of ['brightness','volume','battery'].entries()){
     const selector='[data-percent='+id+'] [role=switch]'
     await barClick(selector)
     if(savedPrefs()[id+'Percent']!==false||!same(await pct(),baseline.map((v,i)=>i===index?false:v)))throw Error('百分比隐藏异常 '+id)
     await barClick(selector)
     if(!savedPrefs()[id+'Percent']||!same(await pct(),baseline))throw Error('百分比恢复异常 '+id)
   }
   results.barStyle={size,gap,baseline}
   for(const [barIconSize,barGap] of [[12,4],[26,32]]){
     change({barIconSize,barGap});await sleep(550)
     const dimensions=await topbar.webContents.executeJavaScript("Array.from(document.querySelectorAll('.finder button:not(.status-clock) svg'),svg=>svg.getBoundingClientRect().width)")
     if(!dimensions.length||dimensions.some(w=>w!==barIconSize))throw Error('图标尺寸不一致 '+dimensions)
     const overflow=await sc.executeJavaScript("(()=>{const n=document.querySelector('.bar-demo .sample-bar');const bounds=n.getBoundingClientRect(),items=[...n.querySelectorAll('.bar-example')].map(el=>el.getBoundingClientRect()).sort((a,b)=>a.left-b.left);return items.some((r,i)=>r.right>bounds.right||r.left<bounds.left||(i&&r.left<items[i-1].right-1))})()")
     if(barIconSize===26||overflow)await take(settings,'bar-large');if(overflow)throw Error('顶部栏预览超出边界 '+barIconSize)
   }
   change({barGap:33,barIconSize:-1})
   if(savedPrefs().barGap!==32||savedPrefs().barIconSize!==26)throw Error('尺寸边界异常')
   await barClick('[data-item=wifi] [role=switch], [data-item=wifi] input[type=checkbox]')
   if(!layout().hidden.includes('wifi')||!await matches())throw Error('项目隐藏失败')
   await barClick('[data-item=volume] [data-move=up]')
   if(layout().right[0]!=='volume'||!await matches())throw Error('排序失败')
   await barClick('[data-item=battery] [data-move=side]')
   if(!layout().left.includes('battery')||!await matches())throw Error('跨栏移动失败')
   await sc.executeJavaScript(`(async()=>{
     const handle=document.querySelector('[data-item=controls] [draggable=true]')
     const dest=document.querySelector('ol[data-side=left]')
     const dataTransfer=new DataTransfer()
     for(const type of ['dragstart','dragover','drop']){
       const node=type==='dragstart'?handle:dest
       node.dispatchEvent(new DragEvent(type,{dataTransfer,bubbles:true,cancelable:true,clientY:dest.getBoundingClientRect().top+1}))
       await new Promise(resolve=>setTimeout(resolve,70))
     }
   })()`)
   await sleep(270)
   if(layout().left[0]!=='controls'||!await matches())throw Error('拖动排序失败')
   const wc = topbar.webContents
   const box = key => wc.executeJavaScript("document.querySelector('[data-action=" + key + "]').getBoundingClientRect().toJSON()")
   const from = await box('volume'), to = await box('folders')
   wc.debugger.attach('1.3')
   try {
     await wc.debugger.sendCommand('Input.dispatchMouseEvent',{type:'mousePressed',x:from.x+from.width/2,y:from.y+from.height/2,button:'left',buttons:1,clickCount:1})
     await wc.debugger.sendCommand('Input.dispatchMouseEvent',{type:'mouseMoved',x:to.left+2,y:to.y+to.height/2,buttons:1})
     await sleep(60)
     await wc.debugger.sendCommand('Input.dispatchMouseEvent',{type:'mouseReleased',x:to.left+2,y:to.y+to.height/2,button:'left',buttons:0,clickCount:1})
   } finally { wc.debugger.detach() }
   await sleep(200)
   const reordered=layout().left
   if(reordered.indexOf('volume')!==reordered.indexOf('folders')-1 || !reordered.includes('volume') || !await matches() || getQuick()?.isVisible())throw Error('顶部栏直接拖动失败')

   results.barDrag=true
   await take(topbar,'custom-bar')
   await tab('外观');await sleep(300);await tab('顶部栏');await sleep(400)
   await barClick('[data-reset-bar]')
   if(!Object.keys(barStyle).every(k=>savedPrefs()[k]===barStyle[k])||!same(layout(),original)||!await matches())throw Error('还原顶部栏失败')
   results.barLayout=true
   await tab('外观');change({showRunning:true});await sleep(400)
   await take(dock,'dock');
   results.readable=['volume','muted','brightness','wifi','bluetooth'].every(k=>devices.state[k]!=null)
   const click=target=>topbar.webContents.executeJavaScript("document.querySelector('[data-action="+target+"]').click()")
   await click('controls');await sleep(2000);await take(getQuick(),'controls')
   const routes={brightness:'display',volume:'sound',wifi:'network-wifi',bluetooth:'bluetooth',battery:'batterysaver',calendar:'dateandtime',desktop:'notifications',shelf:null,controls:null,menu:null,settings:null}
   for(const [key,page] of Object.entries(routes)){
     const accepted=await topbar.webContents.executeJavaScript("!document.querySelector('[data-action="+key+"]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}))")
     await sleep(60)
     if(!accepted||getQuick().isVisible()||!tested.includes('settings:'+key+'='+(page?'ms-settings:'+page:'luma')))throw Error('右键路由错误 '+key)
   }
   results.settingsLinks=tested.splice(0)
   // Only synthetic paths, the isolated profile and intercepted OS actions are used here.
   await click('desktop')
   await click('menu')
   await sleep(750)
   const panelJS=code=>getQuick().webContents.executeJavaScript(code)
   const dockJS=code=>dock.webContents.executeJavaScript(code)
   const hit=async selector=>{await panelJS("document.querySelector("+JSON.stringify(selector)+").click()");await sleep(160)}
   await take(getQuick(),'power-menu')
   for(let i=1;i<=4;i++)await hit('.power-grid button:nth-child('+i+')')
   await hit('.timer-actions .primary')
   if(!await panelJS("document.querySelector('.timer-actions b')?.textContent.includes('关机')"))throw Error('未显示定时关机')
   await hit('.timer-actions button')
   const {dialog,Menu}=require('electron')
   const profile=path.join(app.getPath('userData'),'dock.json')
   const saved=()=>JSON.parse(fs.readFileSync(profile,'utf8'))
   const scratch=path.join(app.getPath('userData'),'测试文件夹')
   fs.mkdirSync(scratch,{recursive:true})
   // Only intercept this isolated profile's atomic rename. No write failure
   // should mutate the live list, even if another preference is saved next.
   async function withFailedSave(action){
     const rename=fs.renameSync,box=dialog.showErrorBox
     let failed=false
     try{
       fs.renameSync=(from,to)=>{
         if(to!==profile)return rename(from,to)
         failed=true
         throw Error('simulated profile write failure')
       }
       dialog.showErrorBox=(title,message)=>{if(title!=='保存设置失败')box(title,message)}
       await action()
       if(!failed)throw Error('保存失败场景未触发')
     } finally {fs.renameSync=rename;dialog.showErrorBox=box}
   }
   await click('folders')
   await sleep(350)
   const picker=dialog.showOpenDialog
   try{
     dialog.showOpenDialog=async()=>({canceled:false,filePaths:[scratch,scratch.toLowerCase(),scratch+path.sep]})
     await hit('.folder-add')
     if(!same(saved().folderPaths,[scratch])||1!==await panelJS("document.querySelectorAll('.folder-open').length"))throw Error('常用文件夹添加失败')
     await hit('.folder-add')
     if(!await panelJS("document.querySelector('.folder-message')?.textContent.includes('已在列表')"))throw Error('常用文件夹去重失败')
     await take(getQuick(),'folder-duplicate')
     await withFailedSave(()=>hit('.folder-remove'))
     if(!await panelJS("document.querySelector('.folder-message')?.textContent.includes('保存失败')"))throw Error('未提示文件夹保存失败')
     await hit('.folder-add')
     if(!await panelJS("document.querySelector('.folder-message')?.textContent.includes('已在列表')"))throw Error('常用文件夹未回滚')
     await hit('.folder-remove')
     if(saved().folderPaths.length||!await panelJS("!!document.querySelector('.folder-empty')"))throw Error('常用文件夹移除失败')
     dialog.showOpenDialog=async()=>({canceled:true,filePaths:[]})
     await hit('.folder-add')
     if(saved().folderPaths.length)throw Error('取消选择后列表意外改变')
     results.folders=true
   } finally {dialog.showOpenDialog=picker}
   await click('shelf')
   await sleep(350)
   await panelJS("window.dock.call('shelf',{action:'clear'})")
   await sleep(200)
   await take(getQuick(),'shelf-empty')
   const documentPath=path.join(scratch,'示例.txt')
   fs.writeFileSync(documentPath,'temporary test file')
   const sample=[documentPath,scratch,documentPath.toLowerCase()]
   const drop=paths=>panelJS("window.dock.call('shelf-drop',"+JSON.stringify(paths)+")")
   await drop(sample)
   await sleep(180)
   if(2!==await panelJS("document.querySelectorAll('.shelf-row').length"))throw Error('暂存架去重或添加失败')
   fs.utimesSync(profile,1000,1000)
   const stamp=fs.statSync(profile).mtimeMs
   await drop(sample)
   await drop([])
   await panelJS("document.querySelector('.file-shelf').dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:new DataTransfer()}))")
   await sleep(100)
   if(fs.statSync(profile).mtimeMs!==stamp)throw Error('未改变暂存架时仍写入配置')
   await hit('.utility-actions button:last-child')
   await take(getQuick(),'shelf-files')
   const exportSelection=()=>panelJS("document.querySelector('.shelf-row').dispatchEvent(new DragEvent('dragstart',{bubbles:true,cancelable:true}))")
   await exportSelection()
   await sleep(200)
   fs.renameSync(documentPath,documentPath+'.moved')
   await exportSelection()
   await sleep(200)
   if(!tested.includes('shelf:drag:1'))throw Error('未过滤已移动的文件')
   await hit('.shelf-row:last-child .tiny:last-child')
   await exportSelection()
   await sleep(200)
   if(!await panelJS("document.querySelector('.utility-bottom').textContent.includes('移除')"))throw Error('失效文件未提示清理')
   await take(getQuick(),'shelf-invalid')
   await hit('.utility-bottom button')
   const overflow=await drop(Array.from({length:205},(_,i)=>path.join(scratch,'文件'+i)))
   if(saved().shelfPaths.length!==200||!overflow?.includes('200'))throw Error('暂存架超出上限')
   await sleep(280)
   await hit('.utility-bottom button')
   if(await panelJS("!!document.querySelector('.shelf-row')")||saved().shelfPaths.length)throw Error('暂存架未清空')
   results.shelf=true
   await dockJS("document.querySelector('[aria-label=回收站]').click()")
   await sleep(800)
   await take(getQuick(),'trash')
   await hit('.trash-total button')
   await hit('.trash-info .primary')
   await panelJS("window.dock.call('trash','empty')")
   await dockJS("window.dock.call('recycle',"+JSON.stringify(sample)+")")
   const dragTo=async (from,to,ratio)=> {
     await dockJS(`(()=>{
       const slots=document.querySelectorAll('.fixed-item'), source=slots[${from}], target=slots[${to}]
       const dataTransfer=new DataTransfer(),rect=target.getBoundingClientRect()
       const emit=(el,type)=>el.dispatchEvent(new DragEvent(type,{dataTransfer,bubbles:true,cancelable:true,clientX:rect.x+rect.width*${ratio},clientY:rect.y+rect.height/2}))
       emit(source,'dragstart');emit(target,'dragover');emit(target,'drop');emit(source,'dragend')
     })()`)
     await sleep(370)
   }
   await dragTo(0,1,.5)
   await dragTo(1,0,.5)
   await take(dock,'grouped')
   await dockJS("document.querySelector('.dock-stack').closest('button').click()")
   await sleep(360)
   if(3!==await panelJS("document.querySelectorAll('.group-app').length"))throw Error('拖放分组失败')
   const beforeRemoval=saved().pins
   const popup=Menu.prototype.popup
   try{
     Menu.prototype.popup=function({callback}){
       try{this.items.find(item=>item.label==='从 Dock 移除').click()}finally{callback()}
     }
     await withFailedSave(async()=>{
       await panelJS("document.querySelector('.group-app').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,button:2}))")
       await sleep(200)
     })
   }finally{Menu.prototype.popup=popup}
   change({barOpacity:saved().prefs.barOpacity})
   if(!same(beforeRemoval,saved().pins)||!getQuick().isVisible())throw Error('Dock 移除失败未回滚')
   results.pinRollback=true
   await hit('.group-app')
   await hit('.utility-bottom button:first-child')
   await panelJS("(()=>{const el=document.querySelector('.rename-group input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,'常用工具');el.dispatchEvent(new Event('input',{bubbles:true}))})()")
   await hit('.rename-group .primary')
   await take(getQuick(),'app-group')
   if('常用工具'!==await panelJS("document.querySelector('h1').textContent"))throw Error('重命名分组失败')
   await hit('.extract')
   await hit('.utility-bottom button:last-child')
   if(await dockJS("!!document.querySelector('.dock-stack')"))throw Error('解散分组失败')
   await dragTo(1,0,.1)
   for(const action of ['notifications','power:shutdown','power:restart','power:sleep','power:lock','trash:empty','trash:open','trash:drop','group:open','shelf:drag:2']){
     if(!tested.includes(action))throw Error('缺少操作 '+action)
   }
   results.utilities=tested.splice(0)
   await click('controls');await sleep(300)
   if(!getQuick().isVisible())throw Error('控制中心左键异常')
   const center=getQuick().webContents
   const tap=async selector=>{
     await center.executeJavaScript("document.querySelector("+JSON.stringify(selector)+").click()")
     await sleep(300)
   }
   await sleep(900)
   results.center=await center.executeJavaScript("(()=>{const n=document.querySelector('.cc-content');return {tiles:n.querySelectorAll('[data-tile]').length,actions:n.querySelectorAll('[data-shortcut]').length,hotspot:n.querySelector('[data-tile=hotspot] small').textContent,overflow:n.scrollWidth>n.clientWidth||n.scrollHeight>n.clientHeight+1,size:[n.scrollWidth,n.clientWidth,n.scrollHeight,n.clientHeight]}})()")
   if(results.center.tiles!==4||results.center.actions!==4||await center.executeJavaScript("!!document.querySelector('[data-shortcut=mute]')"))throw Error('控制中心快捷按钮异常')
   for(const key of ['calculator','desktop','screenshot','windows-settings'])await tap('[data-shortcut='+key+']')
   await tap('[data-tile=hotspot] .cc-detail')
   if(await center.executeJavaScript("!!document.querySelector('[data-tile=hotspot] .cc-toggle:enabled')"))await tap('[data-tile=hotspot] .cc-toggle')
   for(const key of ['shortcut:calculator','shortcut:desktop','shortcut:screenshot','shortcut:hotspot-settings','shortcut:windows-settings'])if(!tested.includes(key))throw Error('快捷操作异常 '+key)
   for(const selector of ['[data-tile=wifi] .cc-detail','[data-tile=bluetooth] .cc-detail','.cc-levels .hw-meter:first-child button','.cc-levels .hw-meter:last-child button','.cc-battery']){
     await tap(selector)
     await tap('[aria-label=返回控制中心]')
     if(!await center.executeJavaScript("!!document.querySelector('.cc-content')"))throw Error('返回控制中心失败')
   }
   results.centerActions=tested.splice(0)
   for(const mode of ['wifi','bluetooth']){
     await click(mode);await sleep(500)
     const wc=getQuick().webContents
     for(let n=0;n<75;n++){
       if(await wc.executeJavaScript("document.querySelector('.conn-list')?.getAttribute('aria-busy')==='false'"))break
       await sleep(160)
     }
     results[mode]={...connections.stats[mode],...await wc.executeJavaScript("({rows:document.querySelectorAll('.conn-row').length,groups:[...document.querySelectorAll('.conn-group h2')].map(el=>el.innerText),overflow:document.querySelector('.connections')?.scrollWidth>innerWidth})")}
     if(mode==='wifi'){
       await wc.executeJavaScript("document.querySelector('.conn-row:enabled:not([data-connected=true]) svg[aria-label]')?.closest('button')?.click()")
       await sleep(360)
       results.passwordInput=await wc.executeJavaScript("document.querySelector('.conn-key input')?.type||null")
     }
     await wc.executeJavaScript("for(const [i,el] of [...document.querySelectorAll('.conn-text bdi')].entries())el.textContent='测试'+('"+mode+"'==='wifi'?'网络':'设备')+' '+(i+1)")
     await sleep(150)
     if(await wc.executeJavaScript("[...document.querySelectorAll('.conn-text bdi')].every(e=>/^测试(设备|网络) [0-9]+$/.test(e.textContent))"))await take(getQuick(),mode+'-layout')
   }
   const press=async key=>{
     const pos=await topbar.webContents.executeJavaScript("(()=>{const b=document.querySelector('[data-action="+key+"]').getBoundingClientRect();return {x:Math.floor(b.x+b.width/2),y:Math.floor(b.y+b.height/2)}})()")
     for(const type of ['mouseMove','mouseDown','mouseUp'])topbar.webContents.sendInputEvent({type,...pos,button:'left',clickCount:1})
     await sleep(850)
   }
   change({barOpacity:0})
   await sleep(400)
   for(const mode of ['volume','brightness','battery','controls']){
     await press(mode)
     const w=getQuick()
     if(!w.isVisible())throw Error('panel hidden: '+mode)
     const wc=w.webContents
     for(let i=0;i<30&&await wc.executeJavaScript("!!document.querySelector('.hw-loading')");i++)await sleep(150)
     await sleep(400)
     results[mode+'Test']=await wc.executeJavaScript("({title:document.querySelector('h1')?.textContent,outputs:document.querySelectorAll('.hw-output').length,screens:document.querySelectorAll('.hw-screens section').length,sliders:document.querySelectorAll('.hw-meter canvas').length,active:document.querySelectorAll('.hw-output[aria-pressed=true]').length})")
     if(mode==='volume'){
        const soundPage=async index=>{
          await wc.executeJavaScript("document.querySelectorAll('.hw-sound-tabs [role=radio]')["+index+"].click()")
          await sleep(350)
        }
        const outputReady=()=>wc.executeJavaScript("!!document.querySelector('.hw-devices[aria-label=播放设备]')&&!!document.querySelector('.hw-meter')&&!document.querySelector('.hw-input,.hw-devices[aria-label=录音设备]')")
        if(!await outputReady())throw Error('声音面板未默认显示输出页')
        await wc.executeJavaScript("document.querySelector('.hw-output:enabled')?.click();document.querySelector('.hw-meter button').click()")
        await sleep(750)
        if(!await panelJS("!!document.querySelector('.hw-mixer')")||tested.includes('muted'))throw Error('应用音量入口异常')
        results.mixerRows=await panelJS("document.querySelectorAll('.hw-mixer .hw-meter').length")
        await take(w,'app-mixer')
        if(results.mixerRows)await hit('.hw-mixer .hw-meter button')
        if(results.mixerRows&&!tested.includes('volume:app-mute'))throw Error('应用静音请求未送达')
        await hit('[aria-label=返回声音输出]')
        await soundPage(1)
        const audio=await wc.executeJavaScript(`(()=>{
          const panel=document.querySelector('[data-panel=volume]')
          const inputs=panel.querySelector('.hw-devices[aria-label=录音设备]')
          const active=inputs.querySelector('[aria-pressed=true]')
          const volume=active?.querySelector('.hw-input-volume')
          return {inputs:inputs.querySelectorAll('.hw-input').length,activeInputs:inputs.querySelectorAll('[aria-pressed=true]').length,
            inputLevel:volume?.textContent,validLevel:!active||!!volume&&/电平不可用|已静音/.test(volume.textContent),
            inactiveVolumes:inputs.querySelectorAll('[aria-pressed=false] .hw-input-volume').length,
            inputOnly:!panel.querySelector('.hw-output,.hw-devices[aria-label=播放设备],.hw-meter'),
            first:!active||active===inputs.querySelector('.hw-input'),overflow:panel.scrollWidth>panel.clientWidth,
            visible:inputs.getBoundingClientRect().top<panel.getBoundingClientRect().bottom}
        })()`)
        Object.assign(results.volumeTest,audio)
        if(!audio.validLevel||audio.inactiveVolumes)throw Error('麦克风电平显示异常')
        if(!audio.inputOnly||!audio.first||audio.activeInputs>1||audio.overflow||!audio.visible)throw Error('麦克风输入列表异常')
        if(audio.activeInputs){
          await hit('.hw-input[aria-pressed=true] i')
          await soundPage(1)
          if(tested.filter(key=>key==='volume:mute-input').length!==2)throw Error('麦克风静音请求未送达')
        }
        await wc.executeJavaScript("document.querySelector('.hw-input[aria-pressed=false]')?.click()")
        await sleep(100)
        if(audio.inputs>1&&!tested.includes('volume:select-input'))throw Error('麦克风切换请求未送达')
        await wc.executeJavaScript("document.querySelectorAll('.hw-input > span[title]').forEach((s,i)=>s.firstChild.textContent='麦克风 '+(i+1))")
        await take(w,'microphone-panel')
        await soundPage(0)
        if(!await outputReady())throw Error('无法返回声音输出页')
        await wc.executeJavaScript("document.querySelectorAll('.hw-output > span[title]').forEach((s,i)=>s.firstChild.textContent='音频输出 '+(i+1))")
     }
     await take(w,mode+'-panel')
     if(mode==='battery'){
       results.powerOptions=await wc.executeJavaScript(`(()=>{
         const modes=[...document.querySelectorAll('button[data-power-mode]')]
         const plans=document.querySelector('select[data-power-plan]')
         const thresholds=document.querySelector('select[data-power-threshold]')
         const panel=document.querySelector('.panel-content')
         return {modes:modes.length,plans:plans?.options.length,thresholds:thresholds?.options.length,overflow:panel.scrollWidth>panel.clientWidth}
       })()`)
       if(!results.powerOptions.modes||!results.powerOptions.plans||!results.powerOptions.thresholds||results.powerOptions.overflow)throw Error('电源菜单选项异常')
       await wc.executeJavaScript(`document.querySelector('button[data-power-mode]:enabled:not([aria-pressed=true])')?.click()`)
       await sleep(2700)
       await wc.executeJavaScript(`(()=>{
         const select=document.querySelector('select[data-power-threshold]:enabled')
         if(select){select.selectedIndex=select.selectedIndex===0?1:0;select.dispatchEvent(new Event('change',{bubbles:true}))}
       })()`)
       await sleep(240)
       results.powerActions=tested.filter(k=>k.startsWith('battery:'))
     }
     if(mode==='brightness'){
       const points=await wc.executeJavaScript("[...document.querySelectorAll('.hw-meter canvas')].map(c=>{const r=c.parentElement.getBoundingClientRect();const current=parseInt(c.closest('.hw-meter').querySelector('output').textContent,10);return {x:Math.round(r.x+(current>=50?0.25:0.75)*r.width),y:Math.round(r.y+r.height/2)}})")
       results.trackHits=await wc.executeJavaScript("window.testLog=[]; for(const key of ['pointerdown','pointerup','pointercancel'])document.addEventListener(key,e=>window.testLog.push([key,e.target.tagName,e.clientX,e.clientY]),true); [...document.querySelectorAll('.hw-meter canvas')].map(c=>{const r=c.parentElement.getBoundingClientRect();return [r.x,r.y,r.width,r.height,document.elementFromPoint(r.x+r.width/2,r.y+r.height/2).className]})")
       for(const point of points){
         for(const type of ['mouseMove','mouseDown','mouseUp']){
           wc.sendInputEvent({type,...point,button:'left',clickCount:1})
           await sleep(70)
         }
         await sleep(130)
       }
       results.pointerLog=await wc.executeJavaScript('window.testLog')
       results.displayRequests=tested.filter(t=>t==='brightness:set').length
     }
   }
   await press('controls');results.controlsDismissed=!getQuick().isVisible()
   await press('controls');results.controlsReopened=getQuick().isVisible()
   await click('volume')
   await topbar.webContents.executeJavaScript("for(const k of ['volume','brightness'])document.querySelector('[data-action='+k+']').dispatchEvent(new WheelEvent('wheel',{deltaY:30,bubbles:true}))")
   await sleep(150)
   results.intercepted=tested
   if(!tested.includes('brightness:adjust:-2'))throw Error('亮度滚轮未使用相对调节')
   if(results.volumeTest.title!=='声音'||results.brightnessTest.title!=='显示器亮度'||results.batteryTest.title!=='电池与电源'||results.controlsTest.title!=='控制中心'||!results.controlsDismissed||!results.controlsReopened)throw Error('顶部面板切换失败')
   if(results.displayRequests!==results.brightnessTest.sliders)throw Error('亮度请求未送达')
   await click('calendar');await sleep(550);await take(getQuick(),'calendar')
   const cal=getQuick().webContents
   const today=await cal.executeJavaScript("document.querySelector('.cal-grid [aria-current=date]').getAttribute('aria-label')")
   await cal.executeJavaScript("document.querySelector('.cal-nav [aria-label=下月]').click()")
   const chosen=()=>cal.executeJavaScript("document.querySelector('.cal-grid [aria-pressed=true]').getAttribute('aria-label')")
   if(await chosen()===today)throw Error('日历翻月失败')
   await cal.executeJavaScript("document.querySelector('.cal-today').click()")
   if(await chosen()!==today)throw Error('日历返回今天失败')
   await click('calendar');await sleep(100)
   const previousCenter=saved().prefs.centerClock
   change({barOpacity:0,dockOpacity:0,centerClock:true,clockStatus:true});await sleep(550);await take(topbar,'transparent');await take(dock,'floating')
   const surfaces=async()=>Promise.all([
     topbar.webContents.executeJavaScript("!!document.querySelector('.finder-glass')"),
     dock.webContents.executeJavaScript("!!document.querySelector('.surface')"),
   ])
   results.zeroBackground=await surfaces()
   results.independentClock=await topbar.webContents.executeJavaScript("!!document.querySelector('.clock-shell [data-glass-host]')")
   if(results.zeroBackground.some(Boolean)||!results.independentClock)throw Error('全透明背景仍挂载或动态时钟异常')
   change({barOpacity:28,dockOpacity:48,centerClock:previousCenter});await sleep(500);await take(topbar,'finder');await take(getSettings(),'settings')
   results.restoredBackground=await surfaces()
   if(!results.restoredBackground.every(Boolean))throw Error('恢复不透明度后未挂载背景')
   results.slider=await getSettings().webContents.executeJavaScript(`[...document.querySelectorAll('.range-row canvas')].map(c=>[c.width,c.height,c.getBoundingClientRect().toJSON()])`)
   await getSettings().webContents.executeJavaScript(`[...document.querySelectorAll('button,[role="radio"],[role="tab"]')].find(b=>b.textContent.includes('位置与行为'))?.click()`)
   await sleep(750);await take(getSettings(),'behavior')
   results.updateRow=await getSettings().webContents.executeJavaScript("document.querySelector('.update-row')?.innerText")
   if(!results.updateRow?.includes(require('./package.json').version)||!results.updateRow.includes('检查更新'))throw Error('更新入口异常')
   change({showRunning:false})
   await sleep(450);await take(dock,'compact')
   const pos=await dock.webContents.executeJavaScript(`(()=>{const r=document.querySelectorAll('.slot')[2].getBoundingClientRect();return {x:Math.round(r.x+r.width/2),y:Math.round(r.y+r.height/2)}})()`)
   dock.webContents.sendInputEvent({type:'mouseMove',...pos})
   await sleep(330);await take(dock,'hover')
   dock.webContents.sendInputEvent({type:'mouseLeave',x:0,y:0})
   change({position:'left',theme:'pearl',showRunning:false})
   await sleep(650);await take(dock,'side')
   change({position:'bottom',theme:'ocean',hide:true})
   await sleep(1000);await take(dock,'hidden')
   host.stop();await sleep(3100);results.recovery=Array.isArray(await host.request('list'))
   change({top:false})
   if(getTopbar() || !topbar.isDestroyed() || dock.isDestroyed())throw Error('关闭顶部栏时窗口未正确释放')
   change({top:true})
   topbar=getTopbar()
   for(let i=0;i<80;i++){
     if(await topbar.webContents.executeJavaScript("!!document.querySelector('[data-action=calendar]')"))break
     await sleep(100)
   }
   if(!topbar.isVisible())throw Error('顶部栏未恢复')
   results.barRecreated=true
   for(let i=0;i<230 && getQuick();i++)await sleep(100)
   if(getQuick() || !cal.isDestroyed())throw Error('闲置面板未释放')
   await click('calendar')
   for(let i=0;i<80;i++){
     if(getQuick()?.isVisible() && await getQuick().webContents.executeJavaScript("!!document.querySelector('.cal-grid')")){
       results.panelRecreated=true
       break
     }
     await sleep(100)
   }
   if(!results.panelRecreated)throw Error('释放后的日历面板未恢复')
   await click('calendar')
   const recent=getQuick()
   await click('controls')
   if(!recent || getQuick()!==recent || !recent.isVisible())throw Error('短时间切换未复用面板')
   results.panelReused=true
 }catch(e){results.error=e.stack}
 results.profile=app.getPath('userData')
 fs.writeFileSync(path.join(dir,'result.json'),JSON.stringify(results,null,2));app.quit()
}
