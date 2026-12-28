// Profile compatibility data is independent of the currently detected inventory.
const RGBModel=(()=>{
 const settings=(e=-1,color='#795aff',b=100)=>({on:true,e,color,color2:'#00dcff',b})
 const profile=(name,e=0,color='#795aff')=>({name,on:true,e,color,color2:'#00dcff',b:85,s:50,devices:{},channels:{}})
 const own=(object,key)=>Object.prototype.hasOwnProperty.call(object,key)
 const microphone=()=>({enabled:true,muted:'#ff0000',unmuted:'#00ff00'})
 const windowsLock=()=>({locked:'#ff0000',unlocked:'#00ff00'})
 const nativeKeyboards=['corsair:k95-platinum','corsair:k70-mk2','corsair:k70-mk2-se','corsair:k70-mk2-lp']
 function cleanButtons(value=[]){
  if(!Array.isArray(value)||value.length>64)throw Error('Associações inválidas')
  return value.map((b,i)=>{
   if(!b||typeof b.source!=='string'||!b.source.startsWith('raw:')||b.source.length>4096||!['mouse4','mouse5',...Array.from({length:12},(_,n)=>'F'+(n+13))].includes(b.control)||!['profile','brightness'].includes(b.action)||value.slice(0,i).some(a=>a.source===b.source&&a.control===b.control))throw Error('Associação inválida')
   return {source:b.source,control:b.control,action:b.action}
  })
 }
 function nextBrightness(value){
  if(!validInt(value,0,100))throw Error('Brilho inválido')
  return value+10>100?0:value+10
 }
 function cleanWindowsLock(value){
  if(value===undefined)return windowsLock()
  if(!value||!['locked','unlocked'].every(key=>typeof value[key]==='string'&&/^#[a-f0-9]{6}$/i.test(value[key])))throw Error('Cores da trava Windows inválidas')
  return {locked:value.locked,unlocked:value.unlocked}
 }
 function cleanMicrophone(value){
  if(value===undefined)return microphone()
  if(!value||typeof value.enabled!=='boolean'||!['muted','unmuted'].every(key=>typeof value[key]==='string'&&/^#[a-f0-9]{6}$/i.test(value[key])))throw Error('Indicador do microfone inválido')
  return {enabled:value.enabled,muted:value.muted,unmuted:value.unmuted}
 }
 function ensure(p,devices){
  for(const d of devices){
   const fresh=!own(p.devices,d.id)
   if(fresh)p.devices[d.id]=settings()
   if(d.id==='corsair:virtuoso-se'&&!p.devices[d.id].microphone)p.devices[d.id].microphone=microphone()
   if(nativeKeyboards.includes(d.id)&&!p.devices[d.id].windowsLock)p.devices[d.id].windowsLock=windowsLock()
   for(const out of d.outputs){
    if(own(p.channels,out.id)){
     const channel=p.channels[out.id]
     if(!channel.enabledSource){
      channel.enabledSource=channel.enabled||p.legacyLinks&&own(p.legacyLinks,out.key)?'legacy':'default'
      if(channel.enabledSource==='default'&&out.enabled&&p.devices[d.id].on&&channel.on)channel.enabled=true
     }
     continue
    }
    let value=settings(),enabled=out.enabled,enabledSource='default'
    if(p.legacyItems){
     const index=p.legacyLinks?.[out.key]??out.legacyIndex
     if(Number.isInteger(index)&&p.legacyItems[index])value={...p.legacyItems[index]}
     if(p.legacyLinks&&own(p.legacyLinks,out.key)){enabled=true;enabledSource='legacy'}
    }
    p.channels[out.id]={...value,enabled,enabledSource}
   }
   if(fresh&&p.legacyItems&&d.outputs.length){
    const values=d.outputs.map(out=>p.channels[out.id])
    const common=values[0]
    if(values.every(v=>v.e===common.e&&v.color===common.color&&v.color2===common.color2&&v.b===common.b)){
     Object.assign(p.devices[d.id],{e:common.e,color:common.color,color2:common.color2,b:common.b})
     for(const v of values){v.e=-1;v.b=100}
    }
   }
  }
 }
 const validInt=(n,min,max)=>Number.isInteger(n)&&n>=min&&n<=max
 function cleanSettings(value,min=-1){
  if(!value||typeof value.on!=='boolean'||!validInt(value.e,min,5)||typeof value.color!=='string'||!/^#[a-f0-9]{6}$/i.test(value.color)||!validInt(value.b,0,100))throw Error('Ajuste inválido')
  const color2=value.color2===undefined?'#00dcff':value.color2
  if(typeof color2!=='string'||!/^#[a-f0-9]{6}$/i.test(color2))throw Error('Segunda cor inválida')
  return {on:value.on,e:value.e,color:value.color,color2,b:value.b}
 }
 function record(value,channel){
  if(!value||typeof value!=='object'||Array.isArray(value)||Object.keys(value).length>2048)throw Error('Registro inválido')
  return Object.fromEntries(Object.entries(value).map(([id,v])=>{
   if(!id||id.length>4096||['__proto__','constructor','prototype'].includes(id))throw Error('Identificador inválido')
   const s=cleanSettings(v)
   if(!channel&&id==='corsair:virtuoso-se')s.microphone=cleanMicrophone(v.microphone)
   if(!channel&&nativeKeyboards.includes(id))s.windowsLock=cleanWindowsLock(v.windowsLock)
   if(channel){
    if(typeof v.enabled!=='boolean')throw Error('Canal inválido')
    s.enabled=v.enabled
    if(v.enabledSource!==undefined){
     if(!['default','legacy','user'].includes(v.enabledSource))throw Error('Origem do canal inválida')
     s.enabledSource=v.enabledSource
    }
   }
   return [id,s]
  }))
 }
 function normalize(p,legacyLinks=null){
  const result={...cleanSettings(p,0),name:p.name,s:p.s,devices:{},channels:{}}
  if(typeof p.name!=='string'||!p.name.trim()||p.name.length>32||!validInt(p.s,1,100))throw Error('Perfil inválido')
  if(Array.isArray(p.items)){
   if(p.items.length!==10)throw Error('Perfil antigo inválido')
   result.legacyItems=p.items.map(x=>cleanSettings(x))
   result.legacyLinks=legacyLinks
  }else{
   result.devices=record(p.devices,false)
   result.channels=record(p.channels,true)
   if(p.legacyItems){
    if(!Array.isArray(p.legacyItems)||p.legacyItems.length!==10)throw Error('Migração inválida')
    result.legacyItems=p.legacyItems.map(x=>cleanSettings(x))
    if(p.legacyLinks)result.legacyLinks=cleanLinks(p.legacyLinks)
   }
  }
  return result
 }
 function cleanLinks(links){
  if(!links||typeof links!=='object'||Array.isArray(links))throw Error('Vínculos inválidos')
  return Object.fromEntries(Object.entries(links).filter(([key,v])=>key.length<=4096&&validInt(v,0,9)))
 }
 function decode(text){
  const data=JSON.parse(text)
  if(!Array.isArray(data.profiles)||!validInt(data.profiles.length,1,500))throw Error('Arquivo inválido')
  return data.profiles.map(p=>normalize(p))
 }
 function load(text){
  if(!text)return {version:2,profiles:[profile('Padrão'),profile('Jogos',2,'#00dcff'),profile('Trabalho',1,'#ffc078')],current:0,buttons:[],keys:[0,0,0,0]}
  const data=JSON.parse(text)
  const legacy=data.version!==2?cleanLinks(data.links||{}):null
  if(!Array.isArray(data.profiles)||!data.profiles.length||data.profiles.length>500)throw Error('Perfis inválidos')
  return {version:2,profiles:data.profiles.map(p=>normalize(p,legacy)),current:validInt(data.current,0,data.profiles.length-1)?data.current:0,
   buttons:cleanButtons(data.buttons),keys:Array.isArray(data.keys)&&data.keys.length===4&&data.keys.every(k=>validInt(k,0,12))?data.keys:[0,0,0,0]}
 }
 return {profile,ensure,load,decode,settings,microphone,cleanMicrophone,windowsLock,nextBrightness,nativeKeyboards,cleanButtons}
})()
