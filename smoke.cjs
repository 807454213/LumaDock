const fs=require('fs'),path=require('path')
const sleep=ms=>new Promise(r=>setTimeout(r,ms))
module.exports=async context=>{
 let {app,dock,topbar,getTopbar,preferences,getSettings,getQuick,change,host,devices,tested,connections}=context
 const dir=path.join(process.cwd(),'checks')
 fs.mkdirSync(dir,{recursive:true})
 const results={}
 async function take(w,name){
   // A recreated or occluded window may not have submitted a frame yet.
   // Retry only that compositor error or an empty frame, with a fixed deadline.
   const end=Date.now()+7000
   let img
   while(!img || img.isEmpty()){
     if(Date.now()>=end)throw Error('截图超时 '+name)
     let timer
     try{
       img=await Promise.race([w.webContents.capturePage(undefined,{stayHidden:true,stayAwake:true}),
         new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error('截图超时 '+name)),end-Date.now())})])
     }catch(err){
       if(!/UnknownVizError/.test(err.message))throw err
     }finally{clearTimeout(timer)}
     if(!img || img.isEmpty()){w.webContents.invalidate();await sleep(90)}
   }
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
     let count=0
     for(let n=0;n<30 && count<6;n++){
       count=await dock.webContents.executeJavaScript("document.querySelectorAll('.slot .tile-"+appPack+"').length")
       if(count<6)await sleep(70)
     }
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
   if(await sc.executeJavaScript("!!document.querySelector('[data-item=media]')") ||
      await topbar.webContents.executeJavaScript("!!document.querySelector('[data-action=media]')"))throw Error('旧播放器仍在布局中')
   if(!await sc.executeJavaScript("!!document.querySelector('[data-clock=islandMusic] [role=switch]')"))throw Error('灵动岛音乐开关缺失')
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
   if(!idleClock?.time||idleClock.glass)throw Error('动态时钟未加载')
   const themes=Object.keys(require('./island-themes.json'))
   const themeButtons=await sc.executeJavaScript("[...document.querySelectorAll('.island-choices button')].map(b=>b.dataset.islandTheme)")
   if(!same(themes,themeButtons)||await sc.executeJavaScript("document.querySelector('.bar-clock').innerText.includes('}')"))throw Error('灵动岛主题设置显示异常')
   for(const id of [...themes,barStyle.islandTheme]){
     await barClick('.island-choices [data-island-theme='+id+']')
     const selected=await sc.executeJavaScript("document.querySelector('.island-choices [aria-pressed=true]')?.dataset.islandTheme")
     const sample=await sc.executeJavaScript("document.querySelector('.sample-status')?.dataset.islandTheme")
     const live=await topbar.webContents.executeJavaScript("document.querySelector('.status-clock')?.dataset.islandTheme")
     const placement=await clockPlacement()
     if([savedPrefs().islandTheme,selected,sample,live].some(v=>v!==id)||!placement.center||!placement.clear||
        (await clockState())?.glass!==(id==='glass'))throw Error('灵动岛主题未同步或表面未释放 '+id)
     if(id==='glass')await take(settings,'island-theme-picker')
   }
   change({islandTheme:'unknown'})
   if(savedPrefs().islandTheme!==barStyle.islandTheme)throw Error('接受了无效主题')
   results.islandThemes=themes
   await topbar.webContents.executeJavaScript("window.dock.call('shelf-drop',['C:/Demo/设计方案.pdf'])")
   await sleep(550)
   const expandedClock=await clockState()
   if(expandedClock?.kind!=='shelf'||expandedClock.width>392||!expandedClock.time||!(await clockPlacement()).center)throw Error('动态状态未展开')
   await take(topbar,'clock-status')
   for(let n=0;n<35&&(await clockState())?.kind!=='idle';n++)await sleep(100)
   await sleep(320)
   if((await clockState())?.width!==idleClock.width)throw Error('动态状态未收起')
   await barClick('[data-clock=clockStatus] [role=switch]')
   if(await clockState()||!savedPrefs().centerClock||!(await clockPlacement()).center)throw Error('关闭动态状态异常')
   await barClick('[data-clock=clockStatus] [role=switch]')
   if(!(await clockState())?.time|| (await clockState()).glass)throw Error('重新启用动态状态失败')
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
     // The island is a group with internal buttons, not a resizable toolbar icon.
     const dimensions=await topbar.webContents.executeJavaScript("Array.from(document.querySelectorAll('.finder button[data-action] svg'),svg=>svg.getBoundingClientRect().width)")
     const dial=await topbar.webContents.executeJavaScript("document.querySelector('.clock-time .clock-dial')?.getBoundingClientRect().width")
     if(dial!==20)throw Error('设置两侧图标大小不应拉伸表盘 '+dial)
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
   results.quickFrames=await exerciseQuickFrames(getQuick(),click)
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
   results.folderDrop=await exerciseFolderDrop({...context,topbar},dir)
   results.glassDrop=await topbar.webContents.executeJavaScript("!document.querySelector('.drop-glass')")
   if(!results.glassDrop)throw Error('拖放玻璃没有释放')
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
   results.independentClock=await topbar.webContents.executeJavaScript("!!document.querySelector('.clock-shell .clock-lens')&&!document.querySelector('.clock-shell [data-glass-host]')")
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
   change({centerClock:true,clockStatus:true})
   await exerciseIsland({...context,topbar}, dir, results)
   const recent=getQuick()
   await sleep(28000)
   if(!recent || getQuick()!==recent || recent.isVisible() || recent.isDestroyed())throw Error('热面板提前释放或仍在显示')
   const panelScripts=()=>recent.webContents.executeJavaScript("[...document.querySelectorAll('script[src],link[href]')].map(el=>(el.src||el.href).split('/').pop())")
   const lean=async()=>!(await panelScripts()).some(f=>/^(main|QuickPanel|glass-card|Switch|RangeSlider)-.*[.]js$/.test(f))
   if(!(await lean()))throw Error('工具关闭后未释放组件和第二份运行库')
   const parked=async()=>{
     const size=recent.getContentBounds()
     return !recent.isVisible() && size.width<180 && size.height<180 &&
       await recent.webContents.executeJavaScript("document.hidden && !document.querySelector('#root > *')")
   }
   if(!(await parked()))throw Error('工具关闭后仍保留大尺寸面板')
   const hoverClock=async on=>{
     const x=Math.round(topbar.getContentBounds().width/2)
     topbar.webContents.sendInputEvent({type:'mouseMove',x:on?x:x-280,y:18})
     await sleep(430)
   }
   await hoverClock(false)
   await hoverClock(true)
   if(recent.getOpacity()!==0||!await recent.webContents.executeJavaScript("!!document.querySelector('main[inert] .cal-grid')"))throw Error('悬停未预绘只读日历')
   await hoverClock(false)
   if(recent.isVisible()||await recent.webContents.executeJavaScript("!!document.querySelector('#root > *')"))throw Error('移开后未释放日历预览')
   results.primeReleased=true
   await sleep(1600)
   if(!(await parked()))throw Error('移开后未缩小隐藏面板')
   results.panelParked=true
   await hoverClock(true)
   await recent.webContents.executeJavaScript("window.primedGrid=document.querySelector('main[inert] .cal-grid');void 0")
   await click('calendar')
   await sleep(250)
   if(!recent.isVisible()||recent.getOpacity()!==1||!await recent.webContents.executeJavaScript("!!document.querySelector('main:not([inert]) .cal-grid')"))throw Error('空闲后的日历面板未恢复')
   results.primeReused=await recent.webContents.executeJavaScript("window.primedGrid===document.querySelector('.cal-grid')")
   await recent.webContents.executeJavaScript("delete window.primedGrid")
   if(!results.primeReused||recent.getContentBounds().width<300)throw Error('预绘日历未复用或未恢复尺寸')
   if(!(await lean()))throw Error('日历未使用共享渲染路径')
   results.leanPanel=await panelScripts()
   results.panelHot=true
   await click('calendar')
   await sleep(100)
   await click('controls')
   if(!recent || getQuick()!==recent || !recent.isVisible())throw Error('短时间切换未复用面板')
   results.panelReused=true
 }catch(e){results.error=e.stack}
 results.profile=app.getPath('userData')
 fs.writeFileSync(path.join(dir,'result.json'),JSON.stringify(results,null,2));app.quit()
}

// Simulate a busy renderer without blocking Electron's main thread. A reused
// window may still contain the previous frame when the next click repositions it.
async function exerciseQuickFrames(panel, click) {
  const wc = panel.webContents
  const title = () => wc.executeJavaScript("document.querySelector('h1')?.textContent")
  const visible = () => panel.isVisible() && panel.getOpacity() > 0
  async function waitFor(check, error) {
    const until = Date.now() + 3000
    while (!await check()) {
      if (Date.now() > until) throw Error(error)
      await sleep(10)
    }
  }
  async function switchTo(mode, expected, previousFrame) {
    const pending = []
    const send = wc.send
    wc.send = function(channel, ...args) {
      if (channel === 'state') pending.push(args)
      else return send.call(this, channel, ...args)
    }
    try {
      if (previousFrame) await wc.executeJavaScript("window.dock.call('dismiss')")
      await click(mode)
      await waitFor(() => pending.some(([patch]) => patch.quickMode === mode), '未收到面板切换 ' + mode)
      if (previousFrame) {
        // A delayed paint from the old page must never reveal a newer request.
        await wc.executeJavaScript("window.dock.call('quick-painted'," + previousFrame + ")")
      }
      if (visible()) throw Error('切换到' + expected + '时闪现了' + await title())
    } finally {
      wc.send = send
      for (const args of pending) wc.send('state', ...args)
    }
    await waitFor(async () => visible() && await title() === expected, '未显示新页面 ' + expected)
    return pending.find(([patch]) => patch.quickMode === mode)[0].quickFrame
  }
  await waitFor(async () => visible() && await title() === '控制中心', '控制中心未就绪')
  const volumeFrame = await switchTo('volume', '声音')
  if (!Number.isSafeInteger(volumeFrame)) throw Error('未收到有效的面板帧编号')
  await switchTo('controls', '控制中心', volumeFrame)
  return true
}

// Use the installed views and IPC routes with read-only activity fixtures. Never
// start playback, schedule a real shutdown, adjust volume or download an update.
async function exerciseIsland({ app, dock, topbar, getSettings, getQuick, change, devices, hardware, media, utilities, updates, send }, dir, results) {
  const bar = topbar.webContents
  const run = code => bar.executeJavaScript(code)
  const prefs = JSON.parse(fs.readFileSync(path.join(app.getPath('userData'), 'dock.json'), 'utf8')).prefs
  const current = () => run("document.querySelector('.clock-shell')?.dataset.kind")
  const click = selector => run('document.querySelector(' + JSON.stringify(selector) + ').click()')
  async function waitFor(check, error, timeout = 3500) {
    const until = Date.now() + timeout
    do {
      if (await check()) return
      await sleep(45)
    } while (Date.now() < until)
    throw Error(error + ' (' + await current() + ')')
  }
  const expect = kind => waitFor(async () => (await current()) === kind, '未显示 ' + kind)
  const center = Math.round(topbar.getContentBounds().width / 2)
  async function hover(on) {
    const x = on && await current() === 'music'
      ? await run("(()=>{const r=document.querySelector('.clock-note').getBoundingClientRect();return Math.round(r.left+r.width/2)})()")
      : on ? center : center - 270
    bar.sendInputEvent({ type: 'mouseMove', x, y: 18 })
    await sleep(330)
  }
  async function capture(name) {
    await sleep(320)
    await waitFor(() => run(`(()=>{
      const shell=document.querySelector('.clock-shell')
      if(!shell || Math.abs(shell.offsetWidth-shell.querySelector('.clock-lens').offsetWidth)>1)return false
      return !shell.getAnimations({subtree:true}).some(a=>a.playState==='running' && Number.isFinite(a.effect.getTiming().iterations))
    })()`), '动画未结束 ' + name, 1300)
    // A recreated bar may not have submitted its first compositor frame yet.
    const rect = { x: center - 236, y: 0, width: 472, height: 39 }
    let img
    await waitFor(async () => {
      try {
        img = await bar.capturePage(rect, { stayHidden: true, stayAwake: true })
        if (!img.isEmpty()) return true
      } catch (err) {
        if (!/UnknownVizError/.test(err.message)) throw err
      }
      bar.invalidate()
      return false
    }, '无法截取 ' + name)
    fs.writeFileSync(path.join(dir, 'island-' + name + '.png'), img.toPNG())
  }
  const quick = () => getQuick().webContents
  async function dismiss() {
    await quick().executeJavaScript("window.dock.call('dismiss')")
    await waitFor(async () => !getQuick().isVisible() && await quick().executeJavaScript(
      "!document.querySelector('#root > *, canvas, [data-glass-host]')"), '面板未清空')
  }
  async function route(button, selector) {
    await click(button)
    await waitFor(async () => getQuick()?.isVisible() && getQuick().getOpacity() === 1 && await quick().executeJavaScript(
      '!!document.querySelector(' + JSON.stringify(selector) + ')'), '未打开 ' + selector)
    await dismiss()
  }
  const saved = []
  function stub(object, key, value) {
    const original = Object.getOwnPropertyDescriptor(object, key)
    saved.push(() => Object.defineProperty(object, key, original))
    Object.defineProperty(object, key, { configurable: true, ...value })
  }
  let track = {}, deadline = 0, reads = 0
  const commands = []
  const previous = updates.state.progress
  const volume = { ...devices.state, volume: 32, muted: false }
  try {
    // The test bar can be occluded by the live desktop while we capture.
    bar.setBackgroundThrottling(false)
    stub(media, 'state', { get: () => track })
    let musicEnabled = false
    stub(media, 'enable', { value: on => { musicEnabled = on } })
    stub(media, 'showDetails', { value: () => {} })
    let seekTo
    const cover = require('electron').nativeImage.createFromPath(path.join(__dirname, 'luma.png')).toDataURL()
    let coverReads = 0
    stub(media, 'cover', { value: async song => {
      coverReads++
      return song.title === '海岸线' ? cover : null
    } })
    stub(media, 'control', { value: async (action, source, detail) => {
      if (source !== track.source) return false
      if (action === 'seek') {
        seekTo = detail.seconds
        return true
      }
      commands.push(action)
      if (action === 'next' || action === 'previous') track = { ...track, title: action === 'next' ? '月光' : '海岸线' }
      else track = { ...track, playing: action === 'play', status: action === 'play' ? 'Playing' : 'Paused' }
      send()
      return true
    } })
    stub(utilities, 'deadline', { get: () => deadline })
    stub(devices, 'state', { get: () => volume })
    for (const reader of [devices, hardware]) {
      const original = reader.open
      stub(reader, 'open', { value: mode => { if (mode) reads++; return original.call(reader, mode) } })
    }
    change({ centerClock: true, clockStatus: true, barOpacity: 96, theme: 'pearl', motion: true,
      dateFormat: 'md', showSeconds: false, showWeekday: true,
      islandMusic: true, barLayout: { ...prefs.barLayout, hidden: prefs.barLayout.hidden.filter(k => k !== 'calendar') } })
    await hover(false)
    await expect('idle')
    await capture('idle')
    await hover(true)
    await expect('date')
    await capture('hover')
    await hover(false)
    await waitFor(() => getQuick() && !getQuick().webContents.isLoading(), '空壳未预热')
    const panel = getQuick()
    results.sharedPanel = quick().getOSProcessId() === dock.webContents.getOSProcessId()
    const elapsed = []
    for (let i = 0; i < 5; i++) {
      await quick().executeJavaScript(`(()=>{window.mountedAt=0
        const observer=new MutationObserver(()=>{
          if(!document.querySelector('.cal-grid'))return
          window.mountedAt=performance.timeOrigin+performance.now()
          observer.disconnect()
        })
        observer.observe(document.querySelector('#root'),{childList:true})
        return true})()`)
      const start = await run("(()=>{const b=document.querySelector('.clock-time');const t=performance.timeOrigin+performance.now();b.click();return t})()")
      await waitFor(async () => panel.isVisible() && panel.getOpacity() === 1 && await quick().executeJavaScript('window.mountedAt'), '热面板未显示')
      elapsed.push(+(await quick().executeJavaScript('window.mountedAt') - start).toFixed(1))
      await dismiss()
      await sleep(230)
    }
    results.islandMs = elapsed
    if (reads || getQuick() !== panel || [...elapsed].sort((a,b) => a-b)[2] > 75) throw Error('日历响应或设备隔离异常 ' + elapsed + ' reads=' + reads)
    track = { title: '海岸线', artist: 'Luma', source: 'test', status: 'Playing', playing: true, previous: true, next: true, pause: true, play: true }
    send()
    await expect('music')
    if (!musicEnabled || await run("!!document.querySelector('[data-action=media]')")) throw Error('出现重复播放器或音乐未开启')
    change({ islandMusic:false })
    // Establish a fresh enter/leave on the date button after the music
    // button unmounts. The previous pointer target may no longer exist.
    await hover(true)
    await expect('date')
    await hover(false)
    await expect('idle')
    if (musicEnabled) throw Error('关闭灵动岛音乐后助手仍在运行')
    change({ islandMusic:true })
    await expect('music')
    change({ clockStatus:false })
    if (musicEnabled) throw Error('隐藏灵动岛后助手仍在运行')
    await waitFor(async () => !await current(), '动态状态未关闭')
    change({ clockStatus:true })
    await expect('music')
    if (!musicEnabled) throw Error('重启灵动岛后音乐未恢复')
    results.islandMusic = true
    await hover(false)
    await waitFor(() => run("!document.querySelector('.clock-controls')"), '音乐快捷键未收起')
    await waitFor(() => run("document.querySelector('.clock-art img')?.naturalWidth === 48"), '岛上未显示封面缩略图')
    const wave = () => run("[...document.querySelectorAll('.clock-bars b')].map(b=>b.style.cssText).join('|')")
    const signature = await wave()
    const readsBefore = coverReads
    track = { ...track, position: 17 }
    send()
    await capture('music')
    if (!signature || readsBefore !== coverReads || signature !== await wave()) throw Error('进度变化不应重读封面或重置音条')
    await hover(true)
    await waitFor(() => run("!!document.querySelector('.clock-controls')"), '悬停未展开切歌控制')
    await capture('controls')
    for (const name of ['下一首', '上一首', '暂停', '播放']) {
      await click('.clock-controls [aria-label="' + name + '"]')
      await sleep(130)
      if (name === '下一首' && (signature === await wave() || await run("!!document.querySelector('.clock-art img')"))) {
        throw Error('换歌后音条或封面未切换')
      }
      if (name === '暂停' && await run("!!document.querySelector('.clock-bars[data-playing=true]')")) throw Error('暂停后仍有音条动画')
    }
    if (commands.join() !== 'next,previous,pause,play' || panel.isVisible()) throw Error('悬停控制异常 ' + commands)
    results.islandTransport = commands.slice()
    await hover(false)
    track = { ...track, duration: 180, position: 31, seek: true, seekMin: 0, seekMax: 180 }
    send()
    await click('.clock-note')
    await waitFor(() => quick().executeJavaScript("!!document.querySelector('.media-progress input')"), '音乐详情进度条缺失')
    if (await quick().executeJavaScript("!!document.querySelector('canvas, [data-glass-host]')")) throw Error('音乐详情额外初始化了玻璃表面')
    await quick().executeJavaScript(`(() => {
      const input = document.querySelector('.media-progress input')
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, 73)
      input.dispatchEvent(new Event('input', { bubbles: true }))
    })()`)
    await waitFor(() => seekTo === 73, '详情进度调整未送达')
    await quick().executeJavaScript("document.querySelector('.media-actions [aria-label=下一首]').click()")
    await waitFor(() => quick().executeJavaScript("document.querySelector('.media-song h2')?.textContent === '月光'"), '详情切歌未刷新')
    await dismiss()
    results.islandDetails = true
    await route('.clock-time', '.cal-grid')
    deadline = Date.now() + 28 * 60000
    updates.state.progress = { label:'正在下载', percent:64, resumable:true, stats:{ bytesPerSecond:1024, remainingSeconds:60 } }
    send()
    await waitFor(() => run("document.querySelectorAll('.clock-badge').length===2"), '多活动徽标缺失')
    await capture('badges') // wait for the satellites' entrance before measuring their bounds
    const separate = await run(`(() => {
      const main = document.querySelector('.clock-shell').getBoundingClientRect()
      const [timer, update] = [...document.querySelectorAll('.clock-badge')].map(n => n.getBoundingClientRect())
      return timer.left > main.right && update.left > timer.right &&
        [timer,update].every(b => b.height === b.width && b.width >= 24) &&
        document.querySelector('.clock-badge[data-kind=update] [pathLength]')?.getAttribute('stroke-dasharray') === '64 100'
    })()`)
    if (!separate) throw Error('并发活动小圆岛重叠或进度错误')
    results.islandArt = results.islandSatellites = true
    change({clickMotion:false})
    await waitFor(() => run("document.querySelector('.status-clock')?.dataset.press==='false'"), '未关闭灵动岛按压回弹')
    if (!await run("[...document.querySelectorAll('.clock-shell,.clock-badge')].every(n=>getComputedStyle(n).transitionDuration==='0s')")) {
      throw Error('已关闭点击回弹但仍有外壳过渡')
    }
    change({clickMotion:true})
    await waitFor(() => run("document.querySelector('.status-clock')?.dataset.press==='true'"), '未恢复灵动岛点击回弹')
    results.islandClickMotion = true
    await route('.clock-badge[data-kind=power]', '.power-grid')
    volume.volume = 68
    send()
    await expect('volume')
    await capture('volume')
    await expect('music')
    track = {}
    send()
    await expect('power')
    const download = updates.state.progress
    updates.state.progress = null
    send()
    await capture('power')
    await route('.clock-note', '.power-grid')
    updates.state.progress = download
    deadline = 0
    send()
    await expect('update')
    await capture('update')
    const sc = getSettings().webContents
    await sc.executeJavaScript("[...document.querySelectorAll('header button,header [role=tab],header [role=radio]')].find(b=>b.textContent.trim()==='图标').click()")
    await sleep(150)
    await click('.clock-note')
    await waitFor(() => sc.executeJavaScript("document.querySelector('.update-progress progress')?.value===64"), '更新页未定位')
    updates.state.progress = null
    send()
    await hover(false)
    await expect('idle')
    const file = path.join(dir, 'island-example.txt')
    fs.writeFileSync(file, 'Luma Dock')
    const drag = type => bar.debugger.sendCommand('Input.dispatchDragEvent', {
      type, x: center, y: 18, data: { items: [], files: [file], dragOperationsMask: 1 }
    })
    bar.debugger.attach('1.3')
    try {
      await drag('dragEnter')
      await drag('dragOver')
      await expect('drop')
      await capture('drop')
      await drag('drop')
    } finally { bar.debugger.detach() }
    await expect('shelf')
    if (panel.isVisible()) throw Error('拖入灵动岛不应弹出面板')
    await capture('shelf')
    await route('.clock-note', '.file-shelf')
    if (!JSON.parse(fs.readFileSync(path.join(app.getPath('userData'), 'dock.json'), 'utf8')).shelfPaths?.includes(file)) throw Error('文件未写入暂存架')
    results.islandRoutes = true
  } finally {
    bar.setBackgroundThrottling(true)
    updates.state.progress = previous
    for (const restore of saved.reverse()) restore()
    change({ barLayout:prefs.barLayout, islandMusic:prefs.islandMusic, theme:prefs.theme, barOpacity:prefs.barOpacity, showSeconds:prefs.showSeconds,
      showWeekday:prefs.showWeekday, dateFormat:prefs.dateFormat, motion:prefs.motion, clickMotion:prefs.clickMotion })
    send()
  }
}

module.exports.exerciseIsland = exerciseIsland

// Feed real paths through Chromium's drag store and preload. The OS export
// itself remains intercepted in smoke mode, including multi-selection.
async function exerciseFolderDrop({ app, topbar, getQuick, change }, dir) {
  const root = app.getPath('userData')
  const saved = () => JSON.parse(fs.readFileSync(path.join(root, 'dock.json'), 'utf8'))
  const first = path.join(root, '项目资料'), second = path.join(root, '旅行照片'), file = path.join(root, '说明.txt')
  for (const path of [first, second]) fs.mkdirSync(path, { recursive: true })
  fs.writeFileSync(file, 'test')
  const bar = topbar.webContents, panel = getQuick().webContents
  const run = code => bar.executeJavaScript(code)
  const query = code => panel.executeJavaScript(code)
  const shot = async (wc, name) => {
    const image = await wc.capturePage(undefined, { stayAwake: true, stayHidden: true })
    fs.writeFileSync(path.join(dir, name + '.png'), image.toPNG())
  }
  async function drag(wc, selector, files, check, cancel = false, crossWindow) {
    const point = await wc.executeJavaScript(`(() => {
      const r = document.querySelector('${selector}').getBoundingClientRect()
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
    })()`)
    // Include the very top of the scaled button, where a wider clock notice
    // used to shift the pointer onto the bar's default shelf drop zone.
    const fromShelf = selector === '[data-action=folders] svg'
    if (fromShelf) point.y = 1
    const send = type => wc.debugger.sendCommand('Input.dispatchDragEvent', {
      type, ...point, data: { items: [], files, dragOperationsMask: 1 }
    })
    wc.debugger.attach('1.3')
    try {
      if (fromShelf) bar.send('shelf-dragging', true)
      await send('dragEnter')
      await send('dragOver')
      await sleep(160)
      await check?.()
      if (point.y === 1 && !await run(`document.elementFromPoint(${point.x},1)?.closest('[data-action]')?.dataset.action === 'folders'`)) {
        throw Error('拖放提示移走了收藏入口')
      }
      // CDP's dragCancel only notifies the source. Cross the window edge to
      // deliver the destination's dragleave, as Windows does on cancellation.
      if (cancel) await wc.debugger.sendCommand('Input.dispatchDragEvent', {
        type: 'dragOver', x: -8, y: -8, data: { items: [], files, dragOperationsMask: 1 }
      })
      await crossWindow?.()
      await send(cancel ? 'dragCancel' : 'drop')
    } finally {
      wc.debugger.detach()
      if (fromShelf) bar.send('shelf-dragging', false)
    }
    await sleep(240)
    if (await run("!!document.querySelector('[data-file-drag],.drop-glass')")) throw Error('图标拖入状态未复原')
  }

  const { motion, dateFormat, showWeekday, showSeconds } = saved().prefs
  change({ motion: true, dateFormat: 'none', showWeekday: false, showSeconds: false })
  await sleep(150)
  const glassFor = id => run(`document.querySelectorAll('.drop-glass [data-glass-host]').length===2 &&
    !!document.querySelector('[data-action=${id}] .drop-glass[data-over=true]')`)
  const cues = `[...document.querySelectorAll('[data-action=folders] svg,[data-action=shelf] svg')]
    .filter(el => el.getAnimations().some(a => a.animationName?.startsWith('drop-'))).length`
  await drag(bar, '[data-action=shelf]', [first, file], async () => {
    if (!await glassFor('shelf')) throw Error('暂存架缺少玻璃高亮')
    if (!await run("(()=>{const n=document.querySelector('.clock-note-text');return !!n && n.scrollWidth<=n.clientWidth+1 && n.textContent.includes('暂存')})()")) throw Error('仅显示时间时拖放提示被截断')
    if (!await run("document.querySelector('.finder').dataset.fileDrag === 'shelf'")) throw Error('暂存架未高亮')
    if (await run("!matchMedia('(prefers-reduced-motion:reduce)').matches") && await run(cues) !== 2) throw Error('缺少双图标动效')
    await shot(bar, 'drag-shelf')
  })
  const shelf = saved().shelfPaths
  if (!shelf.includes(first) || !shelf.includes(file) || shelf.length !== 2) throw Error('拖到暂存架失败')
  await query("document.querySelector('.utility-actions button:last-child').click()")
  await sleep(100)
  await query("document.querySelector('.shelf-row').dispatchEvent(new DragEvent('dragstart',{bubbles:true,cancelable:true}))")
  await drag(bar, '[data-action=folders] svg', shelf, async () => {
    await sleep(300)
    if (!await run("document.querySelector('.finder').dataset.fileDrag === 'folders'") ||
        !await query("!!document.querySelector('.file-shelf') && !!document.querySelector('.folder-panel[data-preview] .folder-empty')")) {
      throw Error('从暂存架拖出时未保留来源或没有打开预览')
    }
    if (!await glassFor('folders')) throw Error('收藏入口缺少玻璃高亮')
    await shot(bar, 'drag-favorite')
  })
  await sleep(180)
  if (!await query("document.querySelector('.file-shelf')?.checkVisibility() && document.querySelectorAll('.shelf-row[data-selected=true]').length===2")) {
    throw Error('预览后没有恢复暂存架的选择')
  }
  if (JSON.stringify(saved().folderPaths) !== JSON.stringify([first]) ||
      JSON.stringify(saved().shelfPaths) !== JSON.stringify(shelf)) throw Error('混合拖入未区分目录或改变了暂存架')
  await shot(bar, 'drag-saved')
  await run("document.querySelector('[data-action=folders]').click()")
  await sleep(300)
  await drag(panel, '.folder-open', [first, second, file], async () => {
    if (!await query("!!document.querySelector('.folder-drop')")) throw Error('收藏面板未提示')
    await shot(panel, 'drag-panel')
  })
  if (JSON.stringify(saved().folderPaths) !== JSON.stringify([first, second]) ||
      await query("document.querySelectorAll('.folder-open').length") !== 2) throw Error('面板拖入或去重失败')
  await shot(panel, 'drag-panel-saved')
  await drag(panel, '.folder-panel', [file])
  if (!await query("document.querySelector('.folder-message')?.textContent.includes('可访问')")) throw Error('普通文件未提示')
  await query("window.dock.call('dismiss')")
  const preview = async () => {
    await sleep(310)
    if (!getQuick().isVisible() || !await query("document.querySelectorAll('.folder-panel[data-preview] .folder-open small').length===2")) {
      throw Error('拖动普通文件悬停后未预览两个目录')
    }
  }
  await drag(bar, '[data-action=folders]', [file], preview, true, async () => {
    await drag(panel, '.folder-list li:last-child .folder-open', [file], async () => {
      await sleep(310)
      if (!getQuick().isVisible() || !await query("document.querySelector('.folder-path')?.textContent.endsWith('旅行照片') && document.querySelector('.folder-drop').getBoundingClientRect().bottom <= document.querySelector('.folder-list').getBoundingClientRect().top")) {
        throw Error('拖入预览后目录被遮挡、提前关闭或未更新路径')
      }
      await shot(panel, 'drag-folder-preview')
    }, true)
  })
  if (getQuick().isVisible()) throw Error('取消拖动后临时目录预览未收起')

  // Hold the real stat past the crossing timeout, then verify the visible
  // result, the persisted paths and the eventual return to the source.
  async function previewDrop(item, message, restoreShelf) {
    const stat = fs.promises.stat
    let release, started = false
    const gate = new Promise(resolve => { release = resolve })
    fs.promises.stat = async (name, ...args) => {
      if (name === item) { started = true; await gate }
      return stat(name, ...args)
    }
    try {
      await drag(bar, '[data-action=folders]', [item], preview, true, () =>
        drag(panel, '.folder-open', [item]))
      if (!started || !getQuick().isVisible() || !await query("!!document.querySelector('.folder-panel[data-preview]')") ||
          saved().folderPaths.length !== 2) throw Error('校验完成前预览已收起或提前写入')
    } finally {
      fs.promises.stat = stat
      release()
    }
    const visible = () => query(`(() => {
      const el = document.querySelector('.folder-message')
      return el?.checkVisibility() && el.innerText === ${JSON.stringify(message)} &&
        el.getBoundingClientRect().bottom <= innerHeight
    })()`)
    for (let i = 0; i < 40 && !await visible(); i++) await sleep(50)
    await sleep(400)
    if (!getQuick().isVisible() || !await visible()) throw Error('预览未显示拖入结果 ' + message)
    await shot(panel, restoreShelf ? 'drag-preview-saved' : 'drag-preview-file')
    for (let i = 0; i < 75 && getQuick().isVisible() && await query("!!document.querySelector('.folder-panel')"); i++) await sleep(50)
    if (restoreShelf ? !getQuick().isVisible() || !await query("document.querySelector('.shelf-row[data-selected=true]')?.checkVisibility()")
        : getQuick().isVisible()) throw Error('拖入反馈后没有恢复原面板')
  }
  await previewDrop(file, '请拖入可访问的文件夹。', false)
  if (saved().folderPaths.length !== 2) throw Error('普通文件被写入收藏')
  await run("document.querySelector('[data-action=shelf]').click()")
  await sleep(300)
  await query("document.querySelector('.file-path').click()")
  // Cross and leave before React has committed the first dragenter.
  await drag(bar, '[data-action=folders]', [file], preview, true, () => query(`(() => {
    const target = document.querySelector('.folder-panel'), dataTransfer = new DataTransfer()
    dataTransfer.items.add(new File(['x'], '说明.txt'))
    for (const type of ['dragenter', 'dragleave']) {
      target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }))
    }
  })()`))
  await sleep(180)
  if (!await query("document.querySelector('.shelf-row[data-selected=true]')?.checkVisibility()")) throw Error('取消预览后暂存架选择未恢复')
  const third = path.join(root, '预览收藏')
  fs.mkdirSync(third, { recursive: true })
  await previewDrop(third, '已收藏 1 个文件夹', true)
  if (JSON.stringify(saved().folderPaths) !== JSON.stringify([first, second, third])) throw Error('预览拖入收藏未落盘')
  await run("document.querySelector('[data-action=folders]').click()")
  await sleep(300)
  await query("document.querySelector('.folder-list li:last-child .folder-remove').click()")
  await sleep(120)
  change({ motion: false })
  await sleep(120)
  await drag(bar, '[data-action=folders]', [first], async () => {
    if (!await glassFor('folders') || await run(cues) ||
        await run("[...document.querySelectorAll('.drop-glass')].some(el=>el.getAnimations().length)")) throw Error('关闭动效后未保留静态玻璃')
  }, true)
  if (JSON.stringify(saved().shelfPaths) !== JSON.stringify(shelf) || saved().folderPaths.length !== 2) throw Error('取消拖放改变了列表')
  change({ motion, dateFormat, showWeekday, showSeconds })
  for (let i = 0; i < 2; i++) {
    await query("document.querySelector('.folder-remove').click()")
    await sleep(120)
  }
  await run("document.querySelector('[data-action=shelf]').click()")
  await sleep(300)
  await query("window.dock.call('shelf',{action:'clear'})")
  return true
}

module.exports.exerciseFolderDrop = exerciseFolderDrop
