const $=s=>document.querySelector(s)
const devices=[
 ['keyboard','Teclado','K95 RGB Platinum','Corsair · ABNT2'],
 ['mouse','Mouse','Dark Core RGB Pro SE','Corsair · Wireless'],
 ['headset','Headset','Virtuoso RGB Wireless SE','Corsair · CA-9011180-NA'],
 ['ram','Memória RAM','Vengeance RGB Pro','Corsair · 4 × 8 GB DDR4 3000 MHz'],
 ['gpu','Placa de vídeo','GeForce RTX 4070','MSI · Gaming X Trio 12 GB'],
 ['cooler','Water cooler','H115i RGB Platinum','Corsair · 280 mm'],
 ['board','Placa-mãe','B450 AORUS M','Gigabyte'],
 ['fans','Gabinete · Superior','RS120 ARGB PWM','Corsair · 3 × 120 mm'],
 ['fan','Gabinete · Traseira','RS120 ARGB PWM','Corsair · 1 × 120 mm'],
 ['fans','Radiador','ML140 PRO RGB','Corsair · 2 × 140 mm']]
const pages=['Visão geral','Dispositivos','Perfis','Botões e atalhos','Configurações']
const paths=['M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z','M3 4h18v13H3z M12 17v4 M8 21h8','M2 7l10-5 10 5-10 5z M2 12l10 5 10-5 M2 17l10 5 10-5','M2 5h20v14H2z M6 9h.1 M10 9h.1 M14 9h.1 M18 9h.1 M7 15h10','M4 7h8m4 0h4M4 17h4m4 0h8M16 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M12 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0','M9 6l6 6-6 6','M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0','M12 2v10M6 5a9 9 0 1 0 12 0','M6 6l12 12M6 18L18 6']
const icon=n=>`<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[n]}"/></svg>`
const effects=['Onda arco-íris','Cor fixa','Respiração','Ciclo de cores','Piscar']
const profile=(name,e=0,color='#795aff')=>({name,on:true,e,color,b:85,s:50,items:devices.map(()=>({on:true,e:-1,color,b:100}))})
let state=JSON.parse(localStorage.freeRGB||'null')||{profiles:[profile('Padrão'),profile('Jogos',2,'#00dcff'),profile('Trabalho',1,'#ffc078')],current:0,keys:[0,0,0,0],links:{}}
let page=0,filter=0,targets=[],connected=false,timer,p,lastFrame=''
const escape=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('"','&quot;')
const options=(list,index)=>list.map((v,i)=>`<option value="${i}" ${index===i?'selected':''}>${escape(v)}</option>`).join('')
const toggle=(on,code,label)=>`<input class="switch" aria-label="${label}" type="checkbox" ${on?'checked':''} onchange="${code};save()">`
const range=(obj,key,label)=>`<div class="row"><span class="label" style="color:inherit">${icon(key==='b'?6:4)}${label}</span><b>${obj[key]}%</b></div><input aria-label="${label}" type="range" min="${key==='b'?0:1}" value="${obj[key]}" oninput="edit.${key}=+this.value;this.previousElementSibling.lastChild.textContent=this.value+'%';save()">`
let inventory=[],failures={},generation=0,scanning=false,sending=false
const linked=key=>connected&&key in state.links&&!(key in failures)
let edit
function save(){localStorage.freeRGB=JSON.stringify(state);syncShortcuts()}
function toast(msg){clearTimeout(timer);$('output').hidden=false;$('output').textContent=msg;timer=setTimeout(()=>$('output').hidden=true,3500)}
async function api(action,frame){
 return window.__TAURI__.core.invoke(action,frame?{frame}:{})
}
function go(n){page=n;filter=0;draw()}
function choose(i){state.current=i;save();draw()}
function draw(){
 p=state.profiles[state.current];edit=p
 const active=targets.filter(linked).length
 const nav=i=>`<button title="${pages[i]}" class="${page===i?'active':''}" onclick="go(${i})">${icon(i)}<span>${pages[i]}</span></button>`
 $('nav').innerHTML=[0,1,2,3].map(nav).join('')
 $('footer').innerHTML=nav(4)
 $('header').innerHTML=`<h1>${pages[page]}</h1><div class="actions"><button onclick="go(4)" title="Controladores nativos"><span style="color:${active?'#13b680':'#e8a336'}">●</span>${scanning?'Detectando…':active?active+(active===1?' vínculo':' vínculos'):'Modo prévia'}</button><select aria-label="Perfil ativo" onchange="choose(+this.value)">${options(state.profiles.map(x=>x.name),state.current)}</select></div>`
 let html=''
 if(!page)html=`<div class="hero"><article><div class="row"><span class="label">${icon(7)} Iluminação global</span>${toggle(p.on,'p.on=this.checked','Iluminação global')}</div><h2>${effects[p.e]}</h2><button onclick="editor(-1)"><span class="actions"><span class="dot" style="${[1,2,4].includes(p.e)?'background:'+p.color:''}"></span>Editar efeito</span>${icon(5)}</button>${range(p,'b','Brilho')}</article>${art('hero',-1)}</div>`
 if(page<2){
 const list=devices.map((d,i)=>i).filter(i=>!filter||(filter===1?i<3:i>=3))
 html+=`<div class="row bar"><h2>Meus dispositivos <span class="count">${list.length}</span></h2><select aria-label="Categoria" onchange="filter=+this.value;draw()">${options(['Todos','Periféricos','Componentes internos'],filter)}</select></div><div class="grid">`+list.map(i=>{
 const [type,cat,name,brand]=devices[i]
 return `<div class="card" tabindex="0" onkeydown="if(event.key==='Enter')editor(${i})" onclick="if(event.target.tagName!=='INPUT')editor(${i})"><div class="row">${cat}${toggle(p.items[i].on,'p.items['+i+'].on=this.checked',name)}</div>${art(type,i)}<div class="row"><h3>${name}</h3>${icon(5)}</div><small>${brand}</small>${connected?'<p>'+(targets.some(t=>linked(t)&&state.links[t]===i)?'Vinculado':'Prévia')+'</p>':''}</div>`
 }).join('')+'</div>'
 }
 if(page===2)html='<button class="primary" onclick="rename(-1)">+ Novo perfil</button>'+state.profiles.map((a,i)=>`<div class="panel row"><div><h3>${escape(a.name)}</h3><p>${effects[a.e]} · ${a.b}%</p></div><div class="actions"><button onclick="rename(${i})">Renomear</button><button onclick="choose(${i})" class="${a===p?'active':''}">${a===p?'Ativo':'Ativar'}</button></div></div>`).join('')
 if(page===3)html='<p>Atalhos globais do Windows enquanto o painel estiver aberto. A tecla mantém sua função original. Para botões extras, atribua a tecla correspondente no software do periférico. O áudio usa os dispositivos padrão do Windows.</p>'+['Próximo perfil','Alternar iluminação','Silenciar microfone','Silenciar saída de áudio'].map((a,i)=>`<div class="panel row"><h3>${a}</h3><div class="actions"><select aria-label="${a}" onchange="bindKey(${i},+this.value)">${options(['Desativado',...Array.from({length:12},(_,j)=>'F'+(j+1))],state.keys[i])}</select><button onclick="run(${i})">Executar</button></div></div>`).join('')
 if(page===4)html=`<div class="panel"><h2>Controladores nativos</h2><p style="margin:14px 0">Os dispositivos são detectados automaticamente ao abrir o aplicativo e quando a conexão muda. RAM e placa-mãe precisam do driver PawnIO oficial e de acesso como administrador. Consulte o diagnóstico abaixo. Vincular uma saída aplica o efeito atual. Os vínculos salvos são restaurados automaticamente. Para o H115i, vincule a bomba e o radiador, pois os LEDs não vinculados desse conjunto ficam apagados durante o controle.</p><p role="status">${scanning?'Detectando dispositivos…':'Detecção automática ativa'}</p></div>`+targets.map((t,i)=>`<div class="panel row"><div><b>${escape(t)}</b>${failures[t]?'<p style="color:#bc3648">'+escape(failures[t])+'</p>':''}</div><select onchange="link(${i},+this.value-1)">${options(['Sem vínculo',...devices.map(d=>d[1]+' · '+d[2])],(state.links[t]??-1)+1)}</select></div>`).join('')
 if(page===2)html+='<div class="panel actions"><button onclick="document.querySelector(\'#import\').click()">Importar perfis</button><input id="import" type="file" accept=".json" hidden onchange="importProfiles(this.files[0])"><button onclick="exportProfiles()">Exportar perfis</button></div>'
 if(page===4&&targets.length)html='<div class="panel row"><div><h3>Teste de iluminação</h3><p>Escolha uma saída e controle as cores sem editar o perfil.</p></div><button class="primary" '+(scanning?'disabled':'')+' onclick="testDialog()">Testar luzes</button></div>'+html
 if(page===4&&inventory.length)html+='<h2 class="bar">Diagnóstico</h2>'+inventory.map(x=>'<p class="panel">'+escape(x)+'</p>').join('')
 $('section').innerHTML=html
}
function exportProfiles(){
 const url=URL.createObjectURL(new Blob([JSON.stringify({profiles:state.profiles})],{type:'application/json'}))
 const a=document.createElement('a')
 a.href=url;a.download='FreeRGB.json';a.click()
 setTimeout(()=>URL.revokeObjectURL(url),10000)
}
function decodeProfiles(text){
 const {profiles}=JSON.parse(text)
 const valid=(n,min,max)=>Number.isInteger(n)&&n>=min&&n<=max
 function settings(item,min){
  const {on,e,color,b}=item
  if(typeof on!=='boolean'||!valid(e,min,effects.length-1)||typeof color!=='string'||!/^#[a-f0-9]{6}$/i.test(color)||!valid(b,0,100))throw Error()
  return {on,e,color,b}
 }
 if(!Array.isArray(profiles)||!valid(profiles.length,1,500))throw Error()
 return profiles.map(a=>{
  if(typeof a.name!=='string'||!a.name.trim()||a.name.length>32||!valid(a.s,1,100)||!Array.isArray(a.items)||a.items.length!==devices.length)throw Error()
  return {...settings(a,0),name:a.name,s:a.s,items:a.items.map(x=>settings(x,-1))}
 })
}
async function importProfiles(file){
 if(!file)return
 try{
  if(file.size>2000000)throw Error()
  const incoming=decodeProfiles(await file.text())
  const names=new Set(state.profiles.map(x=>x.name))
  for(const item of incoming){
   const base=item.name
   let i=2
   while(names.has(item.name))item.name=base.slice(0,24)+' ('+(i++)+')'
   names.add(item.name)
  }
  const next={...state,profiles:state.profiles.concat(incoming)}
  localStorage.freeRGB=JSON.stringify(next);state=next
  draw();toast('Perfis adicionados: '+incoming.length)
 }catch{toast('Não foi possível importar o arquivo de perfis.')}
}
function bindKey(i,k){if(k&&state.keys.includes(k))toast('Tecla já atribuída');else state.keys[i]=k;save();draw()}
async function run(i){
 if(i===0)choose((state.current+1)%state.profiles.length)
 else if(i===1){p.on=!p.on;save();draw()}
 else try{toast((i===2?'Microfone':'Áudio')+(await api(i===2?'mic':'sound')?' silenciado':' ativado'))}catch{toast('Dispositivo de áudio indisponível')}
}
function link(i,v){
 const key=targets[i]
 delete failures[key]
 if(v<0)delete state.links[key];else state.links[key]=v
 lastFrame='';save();draw()
}
const modal=$('dialog')
function show(title,body){
 modal.innerHTML=`<div class="row"><h2>${title}</h2><button aria-label="Fechar" onclick="modal.close()">${icon(8)}</button></div>${body}`
 if(!modal.open)modal.showModal()
}
modal.onclose=()=>{endTest();draw()}
const samples=[['Vermelho',[140,0,0]],['Verde',[0,140,0]],['Azul',[0,0,140]],['Violeta',[92,30,140]]]
let trial=null, nextStep
function testDialog(){
 show('Teste de iluminação',`
 <label>Saída<select id="testTarget">${options([...targets,'Todas as saídas disponíveis'],0)}</select></label>
 <p>Escolha uma cor para mantê-la ou inicie a sequência de 16 segundos. As luzes só mudam quando você aciona o teste.</p>
 <p>Para identificar a ligação das ventoinhas, teste ARGB 1 e ARGB 2 separadamente. O mapeamento dos conectores ainda precisa de confirmação. Ventoinhas no mesmo canal recebem o efeito em conjunto. No primeiro uso de uma zona, a zona vizinha sem perfil pode apagar.</p>
 <div class="swatches">${samples.map(([label,c],i)=>`<button onclick="testStep(${i})"><span style="background:rgb(${c.join(',')})"></span>${label}</button>`).join('')}</div>
 <p id="testStatus" role="status">Pronto para iniciar.</p>
 <div class="row"><button class="primary" id="sequence" onclick="testStep(0,true)">Iniciar sequência</button><button id="stopTest" disabled onclick="endTest()">Parar</button></div>
 <p>Ao parar, as saídas vinculadas voltam ao perfil. As demais podem manter a última cor. Bomba e ventoinhas do H115i compartilham o envio e a parte sem vínculo pode apagar.</p>`)
}
function endTest(message='Teste interrompido.'){
 clearTimeout(nextStep)
 if(!trial)return
 trial=null
 lastFrame=''
 if(modal.open&&$('#testStatus')){
  $('#testTarget').disabled=false
  $('#stopTest').disabled=true
  $('#sequence').disabled=false
  $('#testStatus').textContent=message
 }
}
function testStep(i,auto=false){
 clearTimeout(nextStep)
 if(!connected||scanning)return endTest('Reconectando automaticamente. Aguarde a detecção dos dispositivos.')
 const index=+$('#testTarget').value
 const selected=index===targets.length?[...targets]:[targets[index]]
 trial={i,auto,selected,waiting:true}
 $('#testTarget').disabled=true
 $('#sequence').disabled=auto
 $('#stopTest').disabled=false
 $('#testStatus').textContent='Enviando '+samples[i][0].toLowerCase()+'…'
 lastFrame=''
}
function testResponse(current,errors){
 if(!current||trial!==current||!current.waiting)return
 current.waiting=false
 const {i,auto,selected}=current
 const failed=selected.find(key=>errors[key])
 if(failed)return endTest(failed+' · '+errors[failed])
 $('#testStatus').textContent=samples[i][0]+' · envio concluído'+(auto?' · '+(i+1)+' de 4':'')
 if(auto)nextStep=setTimeout(()=>i===3?endTest('Sequência concluída. Confira as cores observadas.'):testStep(i+1,true),4000)
}
function rename(i){
 show(i<0?'Novo perfil':'Renomear perfil',`<form><input type="text" maxlength="32" required placeholder="Nome do perfil" value="${i<0?'':escape(state.profiles[i].name)}"><button class="primary">Salvar</button></form>`)
 $('form').onsubmit=e=>{
 e.preventDefault()
 const name=$('form input').value.trim()
 if(!name||state.profiles.some((x,j)=>j!==i&&x.name===name))return $('form input').select()
 if(i<0){state.profiles.push({...structuredClone(p),name});state.current=state.profiles.length-1}
 else state.profiles[i].name=name
 save();modal.close()
 }
}
function editor(i){
 const global=i<0
 edit=global?p:p.items[i]
 show(global?'Iluminação global':devices[i][2],`
 ${global?'':art(devices[i][0],i)+'<p>'+devices[i][1]+' · '+devices[i][3]+'</p>'}
 Efeito<select onchange="edit.e=+this.value-${global?0:1};save();editor(${i})">${options(global?effects:['Seguir iluminação global',...effects],edit.e+(global?0:1))}</select>
 ${[1,2,4].includes(edit.e)?'<div class="row">Cor<input type="color" value="'+edit.color+'" oninput="edit.color=this.value;save()"></div>':''}
 ${global?range(edit,'s','Velocidade'):range(edit,'b','Brilho relativo')}
 <p style="margin-top:20px">Alterações salvas automaticamente no perfil ${escape(p.name)}.</p><button class="primary" onclick="modal.close()">Concluir</button>`)
}
function effect(i,t){
 const a=i<0?p:p.items[i],src=a.e<0?p:a,e=src.e
 let b=p.on&&a.on?p.b/100*(i<0?1:a.b/100):0
 if(e===2)b*=.55+.45*Math.sin(t)
 if(e===4)b*=Math.sin(t)>0?1:0
 const c=[1,3,5].map(j=>parseInt(src.color.slice(j,j+2),16))
 return {e,b,c,h:t*35%360}
}
function palette({e,b,c,h}){
 return Array.from({length:e===0?48:1},(_,i)=> (e===0||e===3?[0,4,2].map(n=>255*(1-Math.max(0,Math.min(1,Math.abs((n+(h+i*7.5)/60)%6-3)-1)))):c).map(x=>Math.round(x*b)))
}
async function tick(){
 const t=performance.now()/1000*p.s/30
 document.querySelectorAll('.art').forEach(el=>{
 const {e,b,c,h}=effect(+el.dataset.id,t)
 const col=e===3?palette({e,b:1,c,h})[0]:c
 el.style.filter=(e===0?'hue-rotate('+h+'deg)':'grayscale(1)')+' brightness('+(.38+b*.76)+')'
 if(e!==0){
 const [r,g,blue]=col.map(v=>v/255)
 const matrix=[r,g,blue].map(v=>'0 0 '+v+' 0 0').join(' ')+' 0 0 0 1 0'
 el.style.filter+=' url("data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg"><filter id="c"><feColorMatrix values="'+matrix+'"/></filter></svg>')+'#c")'
 }else if(!b)el.style.filter='grayscale(1) brightness(.5)'
 })
 if(connected&&!scanning&&!discovery.pending){
 const frame={}
 for(const key of targets)if(linked(key))frame[key]=palette(effect(state.links[key],t))
 const current=trial
 if(current)for(const key of current.selected)frame[key]=[samples[current.i][1]]
 const json=JSON.stringify(frame)
 if(json!==lastFrame){
  const request=generation
  lastFrame=json
  sending=true
  try{
   const errors=await api('frame',frame)
   testResponse(current,errors)
   if(request===generation&&Object.keys(errors).length){
    Object.assign(failures,errors)
    discovery.retry()
    if(!modal.open)draw()
    toast('Falha em uma saída. Consulte Configurações.')
   }
  }catch{
   if(request===generation){
    endTest('Comunicação interrompida. A reconexão será automática.')
    connected=false;targets=[]
    discovery.retry()
    if(!modal.open)draw()
    toast('Falha de comunicação com o aplicativo.')
   }
  }finally{sending=false}
 }
 }
 setTimeout(tick,80)
}
let registered=''
async function syncShortcuts(){
 const keys=state.keys.join()
 if(registered!==keys){
  registered=keys
  try{await window.__TAURI__.core.invoke('shortcuts',{keys:state.keys})}
  catch{registered='';toast('Atalhos indisponíveis')}
 }
}
window.freeRGBShortcut=i=>{if(!modal.open)run(i)}
const discovery=new DeviceDiscovery({
 scan:()=>api('scan'),
 changed:()=>api('devices_changed'),
 busy:()=>modal.open||sending,
 onBegin:()=>{scanning=true;generation++;if(!modal.open)draw()},
 onResult:result=>{
  targets=result.targets;inventory=result.inventory;failures={}
  connected=!!targets.length;lastFrame=''
 },
 onError:()=>{
  connected=false;targets=[]
  inventory=['Não foi possível detectar os dispositivos. Uma nova tentativa será feita automaticamente.']
 },
 onEnd:()=>{scanning=false;lastFrame='';if(!modal.open)draw()}
})
draw();tick();syncShortcuts();discovery.start()
window.addEventListener('focus',()=>discovery.check())
window.addEventListener('beforeunload',()=>discovery.stop())
