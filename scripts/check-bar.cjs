const {app,BrowserWindow,screen,ipcMain}=require('electron')
const fs=require('fs'),path=require('path'),{execFileSync}=require('child_process')
const wait=ms=>new Promise(r=>setTimeout(r,ms))
const root=path.resolve(__dirname,'..')
const tmp=fs.mkdtempSync(path.join(app.getPath('temp'),'luma-bar-'))
app.setPath('userData',tmp)
const results={}
app.whenReady().then(async()=>{
 const exe=path.join(tmp,'hit.exe')
 execFileSync(path.join(process.env.SystemRoot,'Microsoft.NET/Framework64/v4.0.30319/csc.exe'),['/nologo','/out:'+exe,path.join(__dirname,'hit-test.cs')],{windowsHide:true})
 const {workArea:a,scaleFactor:dpi}=screen.getPrimaryDisplay()
 const win=new BrowserWindow({width:1000,height:39,x:a.x+50,y:a.y+120,transparent:true,frame:false,focusable:false,resizable:false,skipTaskbar:true,alwaysOnTop:true,show:false,webPreferences:{preload:path.join(root,'preload.cjs'),sandbox:true}})
 const wc=win.webContents,hwnd=win.getNativeWindowHandle().readBigUInt64LE().toString()
 const send=barOpacity=>wc.send('state',{active:'测试',prefs:{theme:'ink',barOpacity,barLayout:require('../bar-layout.json'),...require('../bar-style.json')},devices:{volume:65,brightness:76,wifi:true,bluetooth:true}})
 ipcMain.handle('dock',(_,cmd)=>{if(cmd==='ready')send(0)})
 await win.loadFile(path.join(root,'dist/index.html'),{hash:'finder'})
 win.showInactive()
 for(const alpha of [0,50]){
   send(alpha);await wait(950)
   const box=await wc.executeJavaScript("document.querySelector('[data-action=controls]').getBoundingClientRect().toJSON()")
   const args=[box.x+3,box.y+3,box.width-6,box.height-6].map(n=>String(Math.round(n*dpi)))
   results[alpha]=execFileSync(exe,[hwnd,...args],{windowsHide:true,encoding:'utf8'}).trim()
 }
}).catch(e=>{results.error=e.message}).finally(()=>{fs.writeFileSync(path.join(root,'checks/hit.json'),JSON.stringify(results));app.quit()})
