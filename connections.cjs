const path=require('node:path')
const {channel}=require('./devices.cjs')
const messages={
 'access-denied':'Windows 拒绝了网络访问。请检查无线网络与位置权限。',
 'no-adapter':'没有可用的无线网卡。','service-stopped':'Windows 无线网络服务未启动。',
 'password-required':'请输入网络密码。','not-connected':'该网络已断开。','connect-timeout':'连接超时，请确认信号和密码后重试。','disconnect-timeout':'断开超时，请刷新查看当前网络。','id-required':'请选择要切换的网络。','operation-failed':'操作未完成，请刷新后重试。',
 'no-interface':'没有可用的无线网卡。','radio-off':'请先打开无线开关。',
 'not-found':'列表已经变化，请刷新后重试。','invalid-password':'请检查 Wi-Fi 密码。',
 'timeout':'等待连接超时，请刷新确认当前状态。','unsupported':'此设备暂不支持直接连接。'
}
const fail=error=>({items:[],error})
function create({readonly=false,factory=channel}={}){
 const backends={},seen={wifi:new Map(),bluetooth:new Map()},running=new Map()
 const stats={}
 let stopped=false
 async function request(mode,action,id,password){
   const worker=backends[mode]??=factory(path.join(__dirname,'native',mode==='wifi'?'Wifi.exe':'Bluetooth.exe'))
   const payload={action}
   if(id)payload.id=id
   if(password)payload.password=password
   const timeout=action==='pair'?105000:action==='scan'?22000:action==='list'?12000:32000
   const result=await worker.ask(JSON.stringify(payload),timeout)
   if(!result||!Array.isArray(result.items))return fail('设备助手暂时没有响应，请刷新重试。')
   const items=result.items.filter(item=>typeof item?.id==='string'&&typeof item.name==='string')
   if(mode==='bluetooth')items.sort((a,b)=>Number(b.paired)-Number(a.paired)||Number(b.connected)-Number(a.connected)||a.name.localeCompare(b.name,'zh-CN'))
   else items.sort((a,b)=>Number(b.connected)-Number(a.connected)||Number(b.saved)-Number(a.saved)||b.signal-a.signal)
   if(!result.error||items.length)seen[mode]=new Map(items.map(i=>[i.id,i]))
   stats[mode]={count:items.length,connected:items.filter(i=>i.connected).length,paired:items.filter(i=>i.paired).length,
     pairedFirst:items.every((i,n)=>!i.paired||n===0||items[n-1].paired),failed:!!result.error}
   return {items,error:messages[result.error]||(result.error?.startsWith('wlan-')?'无线网卡返回错误 '+result.error.slice(5):result.error)||null}
 }
 async function run({mode,action,id,password}={}){
   if(stopped||!['wifi','bluetooth'].includes(mode)||!['list','scan','connect','disconnect','pair'].includes(action))return fail('无法处理此操作。')
   const read=action==='list'||action==='scan'
   if(!read){
     if(readonly)return fail('检查模式不会更改连接。')
     const item=seen[mode].get(id)
     if(!item)return fail('列表已变化，请刷新后重试。')
     if(mode==='bluetooth'&&!item[{connect:'canConnect',disconnect:'canDisconnect',pair:'canPair'}[action]])return fail('此设备不支持该操作。')
     if(mode==='wifi'&&(action==='pair'||(action==='disconnect'&&!item.connected)))return fail('请重新选择网络。')
     if(password!=null&&(mode!=='wifi'||action!=='connect'||typeof password!=='string'||password.length>128))return fail('请检查密码格式。')
   }
   const previous=running.get(mode)
   if(previous){
     if(read)return previous
     return fail('当前操作尚未完成，请稍后重试。')
   }
   const job=request(mode,action,read?null:id,read?null:password).catch(()=>fail('操作未完成，请刷新后重试。'))
   running.set(mode,job)
   try{return await job}finally{running.delete(mode)}
 }
 return {run,stats,stop(){stopped=true;for(const child of Object.values(backends))child.stop()}}
}
module.exports={create}
