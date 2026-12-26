(async()=>{
 const invoke=window.__TAURI__.core.invoke
 let result='OK'
 try{
  discovery.stop()
  await discovery.pending
  const check=(condition,message)=>{if(!condition)throw Error(message)}
  check(document.querySelectorAll('.card').length===10,'inventário')
  let error=''
  window.addEventListener('error',e=>error=e.message)
  document.querySelector('.card').click()
  if(error)throw Error(error)
  check(document.querySelector('dialog').open,'editor')
  document.querySelector('dialog').close()
  document.querySelectorAll('nav button')[2].click()
  check(document.querySelector('#import'),'perfis')
  const profiles=decodeProfiles(JSON.stringify(state))
  check(profiles.length===state.profiles.length,'importação')
  let rejected=false
  try{decodeProfiles('{"profiles":[{}]}')}catch{rejected=true}
  check(rejected,'validação')
  check(palette({e:1,b:.5,c:[200,40,0]})[0].join()==='100,20,0','brilho')
  check(palette({e:0,b:1,h:0}).length===48,'onda')
  check(Object.keys(await invoke('frame',{frame:{}})).length===0,'quadro vazio')
  let invalid=false
  try{await invoke('frame',{frame:{test:[]}})}catch{invalid=true}
  check(invalid,'validação de quadro')
  document.querySelector('footer button').click()
  check(document.querySelector('.panel button'),'configurações')
  const devices={targets:[...targets],inventory:[...inventory]}
  check(Array.isArray(devices.targets),'USB')
  check(devices.targets.length>0,'detecção automática ao abrir')
  check(!document.querySelector('[onclick="scan(this)"]'),'busca manual removida')
  // Exercise the manual controls without transmitting anything to the real hardware.
  const frames=[]
  api=async(action,frame)=>{
   if(action==='frame')frames.push(structuredClone(frame))
   return {}
  }
  targets=['Simulado A','Simulado B']
  connected=true
  draw()
  document.querySelector('.panel button').click()
  check(modal.open&&!trial,'aguarda início manual')
  document.querySelector('#sequence').click()
  await new Promise(resolve=>setTimeout(resolve,400))
  check(frames.some(f=>f['Simulado A']?.[0][0]===140&&!f['Simulado B']),'saída individual')
  document.querySelector('#stopTest').click()
  check(!trial,'interromper')
  document.querySelector('#testTarget').value='2'
  document.querySelectorAll('.swatches button')[2].click()
  await new Promise(resolve=>setTimeout(resolve,400))
  check(frames.some(f=>f['Simulado A']?.[0][2]===140&&f['Simulado B']?.[0][2]===140),'todas as saídas')
  modal.close()
  result+=' '+JSON.stringify(devices)
 }catch(e){result=String(e)}
 await invoke('smoke_result',{result})
})()
