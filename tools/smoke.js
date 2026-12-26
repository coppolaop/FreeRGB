(async()=>{
 const invoke=window.__TAURI__.core.invoke
 let result='OK'
 try{
  discovery.stop()
  await discovery.pending
  const check=(value,message)=>{if(!value)throw Error(message)}
  const detected=structuredClone(devices)
  check(document.querySelectorAll('.card').length===detected.length,'inventário corresponde à detecção')
  check(!document.querySelector('[onclick="scan(this)"]'),'sem busca manual')
  check(Object.keys(await invoke('frame',{frame:{}})).length===0,'quadro vazio')
  let invalid=false
  try{await invoke('frame',{frame:{test:[]}})}catch{invalid=true}
  check(invalid,'validação de quadro')
  // Simulate a different computer. Nothing below may persist or reach real LEDs.
  save=()=>{}
  const frames=[]
  api=async(action,frame)=>{if(action==='frame')frames.push(structuredClone(frame));return {}}
  const fixture=(id,name,kind,category,enabled)=>({
   id,name,vendor:'Fabricante de teste',kind,category,
   outputs:[{id:id+'/rgb',key:id,name:'Canal RGB',enabled,legacyIndex:null}]
  })
  const a=fixture('Simulado A','Teclado de outro computador','keyboard','peripheral',true)
  const b=fixture('Simulado B','Fita RGB de outro computador','generic','other',false)
  state={version:2,profiles:[profile('Teste automatizado')],current:0,keys:[0,0,0,0]}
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
  result+=' '+JSON.stringify({devices:detected.map(d=>({name:d.name,outputs:d.outputs.length}))})
 }catch(error){result=String(error)}
 await invoke('smoke_result',{result})
})()
