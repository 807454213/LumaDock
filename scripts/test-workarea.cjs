const {app,screen,BrowserWindow}=require('electron')
const workspace=require('../workspace.cjs')
const assert=require('node:assert/strict')
const path=require('node:path'),fs=require('node:fs')
const wait=ms=>new Promise(r=>setTimeout(r,ms))
const result={messages:[]}
app.setPath('userData',fs.mkdtempSync(path.join(app.getPath('temp'),'luma-area-')))
app.on('window-all-closed',()=>{});app.whenReady().then(async()=>{
 let bar
 const service=workspace(screen,rect=>{bar=rect;result.messages.push(rect)},err=>{result.error=String(err)})
 const disp=()=>screen.getPrimaryDisplay()
 const area=()=>disp().workArea
 const reserve=()=>service.sync(disp())
 try{
   result.before=area()
   const test=new BrowserWindow({show:false,opacity:0,skipTaskbar:true,focusable:false,width:480,height:360})
   test.showInactive();test.maximize();await wait(500)
   result.beforeWindow=test.getContentBounds()
   reserve();await wait(1250)
   result.after=area();result.afterWindow=test.getContentBounds()
   assert.equal(result.after.y,result.before.y+39)
   assert.equal(result.afterWindow.y-result.beforeWindow.y,39)
   assert.equal(bar.y,result.before.y)
   const sample=new BrowserWindow({frame:false,show:false,opacity:0,skipTaskbar:true,focusable:false,width:600,height:450})
   sample.showInactive()
   const check=async(x,y,width,height)=>{
     sample.setBounds({x,y,width,height})
     await wait(120)
     const rect=screen.dipToScreenRect(null,sample.getBounds())
     return workspace.intersects({left:rect.x,top:rect.y,right:rect.x+rect.width,bottom:rect.y+rect.height},screen.dipToScreenRect(null,bar))
   }
   const a=area(),half=Math.floor(a.width/2)
   result.halfLeft=await check(a.x,a.y,half,a.height)
   result.halfRight=await check(a.x+half,a.y,half,a.height)
   result.manual=await check(a.x+25,bar.y+12,half,470)
   result.clear=await check(a.x+25,a.y+55,half,470)
   sample.destroy()
   assert.deepEqual([result.halfLeft,result.halfRight,result.manual,result.clear],[false,false,true,false])
   reserve();await wait(650);result.repeat=area()
   service.sync(null);await wait(700);result.off=area()
   reserve();await wait(700);result.on=area()
   test.destroy()
 }finally{service.stop();await wait(750);result.restored=area();assert.deepEqual(result.restored,result.before)}
}).catch(e=>result.error=e.stack).finally(()=>{fs.writeFileSync('checks/workarea.json',JSON.stringify(result,null,2));app.quit()})
