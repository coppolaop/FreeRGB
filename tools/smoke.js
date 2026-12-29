(async()=>{
 const invoke=window.__TAURI__.core.invoke
 let result='OK'
 try{
  discovery.stop()
  await discovery.pending
  const check=(value,message)=>{if(!value)throw Error(message)}
  check(await invoke('update_check')===null,'autoteste não consulta releases externas')
  let updateBlocked=false
  try{await invoke('update_install')}catch{updateBlocked=true}
  check(updateBlocked,'autoteste bloqueia instalação de atualização')
  updater.available=null;drawUpdate()
  check(!document.querySelector('#updateAction'),'sem botão quando não há atualização')
  updater.available={version:'9.0.0'};drawUpdate()
  check(document.querySelector('#updateAction')?.textContent==='Atualizar para v9.0.0','botão identifica a nova versão')
  updater.installing=true;drawUpdate()
  check(document.querySelector('#updateAction')?.disabled,'instalação bloqueia cliques repetidos')
  updater.installing=false;updater.available=null;drawUpdate()
  const detected=structuredClone(devices)
  check(document.querySelectorAll('.card').length===detected.length,'inventário corresponde à detecção')
  check(!document.querySelector('[onclick="scan(this)"]'),'sem busca manual')
  check(Object.keys(await invoke('frame',{frame:{}})).length===0,'quadro vazio')
  let invalid=false
  try{await invoke('frame',{frame:{test:[]}})}catch{invalid=true}
  check(invalid,'validação de quadro')
  for(const command of ['mic','sound']){
   let blocked=false
   try{await invoke(command)}catch{blocked=true}
   check(blocked,'autoteste bloqueia alterações de áudio: '+command)
  }
  let keyboardBlocked=false
  try{await invoke('keyboard_lock_set',{locked:true})}catch(error){keyboardBlocked=String(error).includes('bloqueadas')}
  check(keyboardBlocked,'autoteste bloqueia alteração física de roteamento do teclado')
  // Simulate a different computer. Nothing below may persist or reach real LEDs.
  save=()=>{}
  const frames=[]
  const audioCommands=[]
  const keyboardCommands=[]
  let standardPermission=null
  let simulatedLock=false
  api=async(action,frame,args)=>{
   if(action==='frame')frames.push(structuredClone(frame))
   if(action==='profile_button_status')return []
   if(action==='standard_button_status')return structuredClone(standardButtonStatus)
   if(action==='standard_button_take'){const value=standardPermission;standardPermission=null;return value}
   if(['mic','sound'].includes(action)){audioCommands.push(action);return false}
   if(action==='keyboard_lock_set'){simulatedLock=args.locked;keyboardCommands.push(args.locked)}
   if(['keyboard_lock_set','keyboard_status'].includes(action))return {locked:simulatedLock,active:true,error:null}
   return {}
  }
  const fixture=(id,name,kind,category,enabled)=>({
   id,name,vendor:'Fabricante de teste',kind,category,
   outputs:[{id:id+'/rgb',key:id,name:'Canal RGB',enabled,legacyIndex:null}]
  })
  const a=fixture('Simulado A','Teclado de outro computador','keyboard','peripheral',true)
  const b=fixture('Simulado B','Fita RGB de outro computador','generic','other',false)
  state={version:2,profiles:[profile('Teste automatizado')],current:0,buttons:[],keys:[0,0,0,0]}
  const detect=list=>{discovery.onResult({devices:list,inventory:[]});draw()}
  detect([a,b])
  check(document.querySelectorAll('.card').length===2,'lista dinâmica em outro computador')
  check(document.querySelectorAll('[data-device-id="Simulado A"]').length===1,'identificador de dispositivo')
  check(!document.querySelector('section').textContent.includes('K95'),'nenhum modelo fixo')
  p.channels['Simulado A/rgb'].color='#123456'
  detect([b,a])
  check(p.channels['Simulado A/rgb'].color==='#123456','ajustes não trocam de dispositivo')
  detect([])
  check(document.querySelectorAll('.card').length===0,'remoção ao desconectar')
  check(document.querySelector('section').textContent.includes('Nenhum dispositivo'),'estado vazio')
  detect([a])
  check(document.querySelectorAll('.card').length===1,'reconexão')
  check(p.channels['Simulado A/rgb'].color==='#123456','ajustes preservados')
  document.querySelector('.card').click()
  check(modal.open,'editor')
  const select=document.querySelector('dialog select[aria-label="Canal"]')
  select.value='1';select.dispatchEvent(new Event('change'))
  check(edit===p.channels['Simulado A/rgb'],'edição do canal')
  editor(0)
  const effectSelect=document.querySelector('dialog select[aria-label="Efeito"]')
  effectSelect.value='2';effectSelect.dispatchEvent(new Event('change'))
  check(p.devices[a.id].e===1&&p.channels[a.outputs[0].id].e===-1,'efeito do dispositivo alcança seus canais')
  await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
  go(2)
  check(document.querySelector('#import'),'importação disponível')
  check(decodeProfiles(JSON.stringify(state)).length===1,'exportação de perfil dinâmico')
  detect([a,b]);go(4)
  document.querySelector('.panel button').click()
  check(modal.open&&!trial,'teste aguarda início manual')
  document.querySelector('#sequence').click()
  await new Promise(r=>setTimeout(r,400))
  check(frames.some(f=>f['Simulado A']?.[0][0]===140&&!f['Simulado B']),'teste individual')
  document.querySelector('#stopTest').click()
  check(!trial,'interrupção')
  document.querySelector('#testTarget').value='2'
  document.querySelectorAll('.swatches button')[2].click()
  await new Promise(r=>setTimeout(r,400))
  check(frames.some(f=>f['Simulado A']?.[0][2]===140&&f['Simulado B']?.[0][2]===140),'todas as saídas')
  await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
  const headset=fixture('corsair:virtuoso-se','Virtuoso simulado','headset','peripheral',true)
  detect([headset]);editor(0)
  check(document.querySelector('#micMuted').value==='#ff0000','cor padrão mutado')
  check(document.querySelector('#micUnmuted').value==='#00ff00','cor padrão desmutado')
  const mutedColor=document.querySelector('#micMuted')
  mutedColor.value='#123456';mutedColor.dispatchEvent(new Event('input'))
  check(p.devices[headset.id].microphone.muted==='#123456','editor salva cor de mute')
  check(microphoneConfig().muted.join(',')==='18,52,86','cor enviada ao Rust em RGB')
  check(decodeProfiles(JSON.stringify(state))[0].devices[headset.id].microphone.muted==='#123456','exportação preserva indicador')
  await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
  // Exercise cooling UI through an in-memory transport. Native thermal writes
  // are blocked independently in --autoteste, including if this fixture fails.
  const thermal={sensors:[{id:'cpu.package',name:'CPU simulada',value:40,critical:90},{id:'hydro.liquid',name:'Líquido simulado',value:28,critical:55}],channels:[{id:'hydro.0',name:'Ventoinha simulada',device:'Cooler simulado',rpm:800,actual:40,requested:null,minimum:30,maximum:100,controllable:true,status:'Sem alteração'},{id:'hydro.pump',name:'Bomba simulada',device:'Cooler simulado',rpm:2300,actual:65,controllable:false,status:'Modo da bomba'}],config:{enabled:false,channels:{},pump:1},errors:[],testing:null,guard:false,updated:1}
  const calls=[]
  const originalInvoke=window.__TAURI__.core.invoke
  CoolingUI.setTransportForTests(async(name,args)=>{
   if(name==='cooling_status')return structuredClone(thermal)
   if(name==='cooling_config'){calls.push({name,args});thermal.config=structuredClone(args.config);return}
   if(name==='cooling_test'){calls.push({name,args});thermal.testing=args.channel;return}
   if(name==='cooling_stop'){thermal.testing=null;return}
   return originalInvoke(name,args)
  })
  go(5);await new Promise(r=>setTimeout(r,100));await CoolingUI.refresh()
  check(document.querySelectorAll('.thermal-channel').length===2,'canais térmicos detectados')
  check(document.querySelector('section').textContent.includes('CPU simulada'),'todos os sensores disponíveis')
  check(calls.length===0,'abrir painel não altera velocidade')
  CoolingUI.set('hydro.0','mode','curve')
  check(document.querySelector('textarea').value.endsWith('60:100'),'curva recomendada por domínio')
  await CoolingUI.apply(true)
  check(calls.some(c=>c.name==='cooling_config'&&c.args.config.enabled),'ativação explícita')
  check(!('hydro.pump' in thermal.config.channels),'bomba não recebe curva de ventoinha')
  CoolingUI.curveInput('hydro.0','30:0\n60:100')
  await CoolingUI.apply(false)
  check(!thermal.config.enabled,'desativação permanece disponível com curva inválida na edição')
  await CoolingUI.test('hydro.0')
  check(!document.querySelector('#thermal-testbar').hidden,'interrupção acessível durante teste')
  await CoolingUI.stop()
  check(document.querySelector('#thermal-testbar').hidden,'teste interrompido')
  CoolingUI.setTransportForTests(originalInvoke)
  // Dedicated hardware events use the same persisted global profile choice,
  // and must be ignored during editing, discovery, or after unlinking RGB.
  const keyboard=fixture('corsair:k95-platinum','K95 simulado','keyboard','peripheral',true)
  const mouse=fixture('corsair:dark-core-pro-se','Mouse simulado','mouse','peripheral',true)
  state.profiles=[profile('Primeiro'),profile('Segundo'),profile('Terceiro')];state.current=0
  detect([keyboard,mouse]);scanning=false;go(3)
  check(document.querySelector('section').textContent.includes('atribuição é automática'),'botões dedicados explicados')
  window.freeRGBProfileButton(keyboard.id)
  check(state.current===1,'teclado avança perfil global')
  window.freeRGBProfileButton(mouse.id)
  check(state.current===2,'mouse segue a mesma sequência global')
  window.freeRGBProfileButton(keyboard.id)
  check(state.current===0,'último perfil retorna ao primeiro')
  const otherBrightness=state.profiles[1].b
  p.b=85
  window.freeRGBKeyboardBrightness()
  check(p.b===95,'botão aumenta dez pontos sem arredondar')
  window.freeRGBKeyboardBrightness()
  check(p.b===0,'brilho acima de cem volta a zero')
  window.freeRGBKeyboardBrightness(10)
  check(p.b===100,'dez pressões levam de zero a cem')
  window.freeRGBKeyboardBrightness()
  check(p.b===0&&state.profiles[1].b===otherBrightness,'volta a zero sem alterar outros perfis')
  editor(0)
  const keyboardEdit=edit
  window.freeRGBKeyboardBrightness()
  check(p.b===10&&edit===keyboardEdit,'brilho funciona durante edição sem trocar o objeto editado')
  check(document.querySelector('#windowsUnlocked').value==='#00ff00','indicador liberado verde por padrão')
  const lockedColor=document.querySelector('#windowsLocked')
  lockedColor.value='#123456';lockedColor.dispatchEvent(new Event('input'))
  check(keyboardConfig().locked.join(',')==='18,52,86','cor da trava enviada em RGB')
  await setKeyboardLock(true)
  check(simulatedLock&&keyboardStatus.locked,'controle explícito bloqueia Windows')
  await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
  choose(1)
  check(simulatedLock&&keyboardCommands.length===1,'troca de perfil não libera Windows')
  await setKeyboardLock(false)
  check(!simulatedLock&&keyboardCommands.join(',')==='true,false','desbloqueio explícito')
  choose(0)
  p.channels[keyboard.outputs[0].id].enabled=false
  const unlinkedBrightness=p.b
  window.freeRGBKeyboardBrightness()
  check(p.b===unlinkedBrightness,'evento de brilho sem controle ignorado')
  window.freeRGBProfileButton(keyboard.id)
  check(state.current===0,'botão sem vínculo RGB ignorado')
  window.freeRGBProfileButton(mouse.id)
  check(state.current===1,'outro periférico continua funcionando')
  editor(0)
  window.freeRGBProfileButton(mouse.id)
  check(state.current===1,'troca suspensa durante edição')
  await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
  scanning=true;window.freeRGBProfileButton(mouse.id);scanning=false
  check(state.current===1,'troca suspensa durante redetecção')
  detect([]);window.freeRGBProfileButton(mouse.id)
  check(state.current===1,'evento de periférico desconectado ignorado')
  for(const id of RGBModel.nativeKeyboards.filter(id=>id!=='corsair:k95-platinum')){
   const variant=fixture(id,'Corsair variante simulada','keyboard','peripheral',true)
   detect([variant]);editor(0)
   check(!!document.querySelector('#windowsLocked'),'editor da trava disponível para '+id)
   setKeyboardColor('locked','#abcdef')
   check(keyboardConfig().locked.join(',')==='171,205,239','cores da variante são independentes')
   await new Promise(resolve=>{modal.addEventListener('close',resolve,{once:true});modal.close()})
   p.b=90;window.freeRGBKeyboardBrightness(1,id)
   check(p.b===100,'brilho aceita origem da variante')
   window.freeRGBKeyboardBrightness(1,'corsair:unsupported')
   check(p.b===100,'origem não suportada ignorada')
  }
  state.buttons=[]
  standardButtonStatus={devices:[{source:'raw:mouse:a',name:'Mouse A',controls:['mouse4','mouse5']},{source:'raw:mouse:b',name:'Mouse B',controls:['mouse4']}],error:null}
  go(3)
  check(document.querySelector('#hid-0-0').value==='','HID começa desativado')
  bindStandardButton(0,0,'profile')
  check(state.buttons.length===1&&state.buttons[0].source==='raw:mouse:a','associação explícita por dispositivo')
  const beforeStandard=state.current
  standardPermission={source:'raw:mouse:b',control:'mouse4',action:'profile'}
  await window.freeRGBStandardButton({id:1})
  check(state.current===beforeStandard,'evento de outro dispositivo ignorado')
  standardPermission={...state.buttons[0]}
  await window.freeRGBStandardButton({id:2})
  check(state.current===(beforeStandard+1)%state.profiles.length,'associação HID válida avança uma vez')
  const afterStandard=state.current
  await window.freeRGBStandardButton({id:2})
  check(state.current===afterStandard,'token HID repetido não executa')
  bindStandardButton(0,0,'brightness')
  p.b=100;standardPermission={...state.buttons[0]}
  await window.freeRGBStandardButton({id:3})
  check(p.b===0,'brilho HID volta a zero')
  standardPermission={...state.buttons[0],action:'mic'}
  await window.freeRGBStandardButton({id:4})
  bindStandardButton(0,0,'')
  standardPermission={source:'raw:mouse:a',control:'mouse4',action:'profile'}
  await window.freeRGBStandardButton({id:5})
  check(state.current===afterStandard,'ação de vínculo removido ignorada')
  check(audioCommands.length===0,'perfis, HID, redetecção, editor e atualizações não alteram áudio')
  state.keys=[0,0,5,0]
  window.freeRGBShortcut(2,6)
  window.freeRGBShortcut(2)
  check(audioCommands.length===0,'atalho inválido ou enfileirado de outro vínculo ignorado')
  window.freeRGBShortcut(2,5)
  check(audioCommands.join(',')==='mic','atalho explícito atual executa uma vez')
  state.keys[2]=0
  window.freeRGBShortcut(2,5)
  check(audioCommands.length===1,'atalho desativado não executa evento antigo')
  result+=' '+JSON.stringify({devices:detected.map(d=>({name:d.name,outputs:d.outputs.length}))})
 }catch(error){result=String(error.stack||error)}
 await invoke('smoke_result',{result})
})()
