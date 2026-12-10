const fs=require('fs'),path=require('path')
const src=path.resolve(__dirname,'..'),out=path.join(src,'release','LumaDock-'+require('../package.json').version)
const dst=path.join(out,'resources','app')
fs.mkdirSync(dst,{recursive:true})
fs.cpSync(path.dirname(require('electron')),out,{recursive:true,filter:s=>path.basename(s)!=='default_app.asar'})
// Keep runtime notices separate from the project's own license.
fs.renameSync(path.join(out,'LICENSE'),path.join(out,'LICENSE-electron'))
fs.copyFileSync(path.join(src,'LICENSE'),path.join(out,'LICENSE'))
for(const pkg of ['react','react-dom','scheduler','@ui-sdk/core','@ui-sdk/react','tailwindcss','lucide-react']){
 const dir=path.join(src,'node_modules',pkg)
 const name=pkg.replace('/','-')+'-'+require(path.join(dir,'package.json')).version
 fs.cpSync(path.join(dir,'LICENSE'),path.join(dst,'licenses',name+'.txt'))
}
fs.renameSync(path.join(out,'electron.exe'),path.join(out,'LumaDock.exe'))
for(const f of ['package.json','settings-links.json','bar-layout.json','bar-style.json','main.cjs','preload.cjs','host.cjs','workspace.cjs','native/BarSpace.exe','smoke.cjs','dist','default-pins.cjs','luma.png','LICENSE-liquid-glass','licenses','native/WindowHost.exe','native/Controls.exe','native/Radio.ps1','devices.cjs','connections.cjs','native/Wifi.exe','native/Bluetooth.exe','hardware.cjs','native/Audio.exe','native/Displays.exe','native/PowerMode.exe'])
 fs.cpSync(path.join(src,f),path.join(dst,f),{recursive:true})
if(fs.existsSync(path.join(src,'personal.json'))){
 const pins=require('../personal.json').map(p=>({...p,icon:path.basename(p.icon||'')}))
 for(const {icon} of pins)if(icon)fs.cpSync(path.join(src,'personal-icons',icon),path.join(dst,'personal-icons',icon))
 fs.writeFileSync(path.join(dst,'personal.json'),JSON.stringify(pins,null,2))
}else if(fs.existsSync(path.join(dst,'personal.json'))){
 throw Error('打包目录包含旧的个人配置，请使用新的输出目录。')
}
fs.copyFileSync(path.join(src,'docs','usage.md'),path.join(out,'使用说明.md'))
console.log(path.join(out,'LumaDock.exe'))
