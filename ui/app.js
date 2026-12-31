const $=s=>document.querySelector(s)
let devices=[]
const pages=['Visão geral','Dispositivos','Perfis','Botões e atalhos','Configurações','Resfriamento']
const paths=['M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z','M3 4h18v13H3z M12 17v4 M8 21h8','M2 7l10-5 10 5-10 5z M2 12l10 5 10-5 M2 17l10 5 10-5','M2 5h20v14H2z M6 9h.1 M10 9h.1 M14 9h.1 M18 9h.1 M7 15h10','M4 7h8m4 0h4M4 17h4m4 0h8M16 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M12 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0','M9 6l6 6-6 6','M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1 1m12 12 1 1M5 19l1-1M18 6l1-1M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0','M12 2v10M6 5a9 9 0 1 0 12 0','M6 6l12 12M6 18L18 6','M12 10c-8-9-12 2-3 3-5 10 7 13 7 3 10 3 10-9 1-9 M14 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0']
const icon=n=>`<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[n]}"/></svg>`
const effects=['Onda arco-íris','Cor fixa','Respiração','Ciclo de cores','Piscar','Alternar duas cores']
const profile=RGBModel.profile
let state=RGBModel.load(localStorage.freeRGB)
state.buttons??=[]
if(localStorage.freeRGB&&JSON.parse(localStorage.freeRGB).version!==2&&!localStorage.freeRGBBackupV1){
 localStorage.freeRGBBackupV1=localStorage.freeRGB
}
if(localStorage.freeRGB&&JSON.parse(localStorage.freeRGB).version===2&&!localStorage.freeRGBBackupV2&&state.profiles.some(p=>Object.values(p.channels).some(c=>!c.enabledSource))){
 localStorage.freeRGBBackupV2=localStorage.freeRGB
}
let page=0,filter=0,targets=[],connected=false,timer,p,lastFrame=''
const escape=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('"','&quot;')
const options=(list,index)=>list.map((v,i)=>`<option value="${i}" ${index===i?'selected':''}>${escape(v)}</option>`).join('')
const toggle=(on,code,label)=>`<input class="switch" aria-label="${label}" type="checkbox" ${on?'checked':''} onchange="${code};save()">`
const range=(obj,key,label)=>`<div class="row"><span class="label" style="color:inherit">${icon(key==='b'?6:4)}${label}</span><b>${obj[key]}%</b></div><input aria-label="${label}" type="range" min="${key==='b'?0:1}" value="${obj[key]}" oninput="edit.${key}=+this.value;this.previousElementSibling.lastChild.textContent=this.value+'%';save()">`
let inventory=[],failures={},generation=0,scanning=false,sending=false,nextSendAt=0
let profileButtonStatus=[]
let keyboardStatus={active:false,locked:false,error:null}
let standardButtonStatus={devices:[],error:null}
let registeredButtons='',syncingButtons=false
const nativeKeyboard=()=>devices.find(d=>RGBModel.nativeKeyboards.includes(d.id))
const controlled=out=>connected&&p?.channels[out.id]?.enabled&&!(out.key in failures)
let edit
const updater=new FreeRGBUpdater({invoke:action=>api(action),changed:()=>drawUpdate(),notify:message=>toast(message)})
function drawUpdate(){
 const actions=$('header .actions')
 if(!actions)return
 $('#updateAction')?.remove()
 if(updater.available){
  const button=document.createElement('button');button.id='updateAction';button.className='primary'
  button.textContent=updater.installing?'Atualizando…':'Atualizar para v'+updater.available.version
  button.disabled=updater.installing||updater.checking
  button.title='Baixar, instalar e reiniciar o FreeRGB. Seus ajustes serão preservados.'
  button.onclick=()=>updater.install();actions.prepend(button)
 }
 const status=$('#updateStatus')
 if(status)status.textContent=updater.installing?'Baixando e verificando o pacote. O aplicativo será reiniciado automaticamente.':updater.error||(!updater.checked?'Verificando atualizações…':updater.available?'Nova versão disponível. Use o botão Atualizar no topo da janela.':'Nenhuma atualização disponível.')
}
function save(){localStorage.freeRGB=JSON.stringify(state);syncShortcuts();syncStandardButtons()}
function toast(msg){clearTimeout(timer);$('output').hidden=false;$('output').textContent=msg;timer=setTimeout(()=>$('output').hidden=true,3500)}
async function api(action,frame,args){
 return window.__TAURI__.core.invoke(action,frame?{frame,microphone:microphoneConfig(),keyboard:keyboardConfig()}:args||{})
}
function keyboardConfig(){
 const value=p.devices[nativeKeyboard()?.id]?.windowsLock||RGBModel.windowsLock()
 const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16))
 return {locked:rgb(value.locked),unlocked:rgb(value.unlocked)}
}
function setKeyboardColor(key,value){const id=nativeKeyboard()?.id;if(!id)return;p.devices[id].windowsLock[key]=value;lastFrame='';save()}
function drawKeyboardStatus(){
 const text=$('#windowsLockStatus'),button=$('#windowsLockAction')
 if(text)text.textContent=keyboardStatus.error?'Falha no controle do teclado: '+keyboardStatus.error:!keyboardStatus.active?'Habilite o controle do teclado para usar a trava.':keyboardStatus.locked?'Tecla Windows bloqueada':'Tecla Windows liberada'
 if(button){button.textContent=keyboardStatus.locked?'Liberar tecla Windows':'Bloquear tecla Windows';button.disabled=!keyboardStatus.active}
}
async function refreshKeyboard(){
 if(!nativeKeyboard())return
 try{const status=await api('keyboard_status');if(typeof status?.locked==='boolean'){keyboardStatus=status;drawKeyboardStatus()}}catch{}
}
async function setKeyboardLock(locked){
 try{keyboardStatus=await api('keyboard_lock_set',null,{locked,source:nativeKeyboard()?.id});drawKeyboardStatus()}
 catch(error){toast('Não foi possível alterar a trava: '+String(error))}
}
function microphoneConfig(){
 const value=p.devices['corsair:virtuoso-se']?.microphone||RGBModel.microphone()
 const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16))
 return {enabled:value.enabled,muted:rgb(value.muted),unmuted:rgb(value.unmuted)}
}
function setMicrophone(key,value){p.devices['corsair:virtuoso-se'].microphone[key]=value;lastFrame='';save()}
async function refreshMicrophone(){
 if(!devices.some(d=>d.id==='corsair:virtuoso-se'))return
 try{
  const status=await api('microphone_status')
  const el=$('#microphoneStatus')
  if(status.transportError)lastFrame=''
  if(el)el.textContent=status.buttonError?'Falha no botão do headset: '+status.buttonError:status.transportError?'Falha ao atualizar indicador: '+status.transportError:status.error?'Estado indisponível: '+status.error:status.muted===null?'Aguardando leitura do microfone…':status.muted?'Microfone mutado':'Microfone desmutado'
 }catch{}
}
function go(n){page=n;filter=0;draw();if(n===3)refreshProfileButtons()}
function choose(i){state.current=i;save();draw()}
function draw(){
 p=state.profiles[state.current];edit=p
 const outputs=devices.flatMap(d=>d.outputs)
 const active=outputs.filter(controlled).length
 const nav=i=>`<button title="${pages[i]}" class="${page===i?'active':''}" onclick="go(${i})">${icon(i===5?9:i)}<span>${pages[i]}</span></button>`
 $('nav').innerHTML=[0,1,5,2,3].map(nav).join('')
 $('footer').innerHTML=nav(4)
 $('header').innerHTML=`<h1>${pages[page]}</h1><div class="actions"><button onclick="go(4)" title="Dispositivos reconhecidos"><span style="color:${connected?'#13b680':'#e8a336'}">●</span>${scanning?'Detectando…':devices.length+' reconhecidos'}</button><select aria-label="Perfil ativo" onchange="choose(+this.value)">${options(state.profiles.map(x=>x.name),state.current)}</select></div>`
 let html=''
 if(!page)html=`<div class="hero"><article><div class="row"><span class="label">${icon(7)} Iluminação global</span>${toggle(p.on,'p.on=this.checked','Iluminação global')}</div><h2>${effects[p.e]}</h2><button onclick="editor(-1)"><span class="actions"><span class="dot" style="${[1,2,4].includes(p.e)?'background:'+p.color:''}"></span>Editar efeito</span>${icon(5)}</button>${range(p,'b','Brilho')}</article>${art('hero',-1)}</div>`
 if(page<2){
  const list=devices.map((d,i)=>i).filter(i=>!filter||devices[i].category===['','peripheral','internal','other'][filter])
  html+=`<div class="row bar"><h2>Meus dispositivos <span class="count">${list.length}</span></h2><select aria-label="Categoria" onchange="filter=+this.value;draw()">${options(['Todos','Periféricos','Componentes internos','Outros'],filter)}</select></div>`
  if(!list.length)html+=`<div class="panel"><h3>${scanning?'Detectando dispositivos…':'Nenhum dispositivo compatível encontrado'}</h3><p>${filter?'Nenhum dispositivo reconhecido nesta categoria.':'Os controladores reconhecidos neste computador aparecerão aqui automaticamente. Consulte Configurações para ver o diagnóstico.'}</p></div>`
  html+='<div class="grid">'+list.map(i=>{
   const d=devices[i],value=p.devices[d.id]
   const enabled=value.on&&d.outputs.some(out=>p.channels[out.id].enabled&&p.channels[out.id].on)
   const category={keyboard:'Teclado',mouse:'Mouse',headset:'Headset',ram:'Memória RAM',gpu:'Placa de vídeo',cooler:'Water cooler',board:'Placa-mãe',generic:'Iluminação RGB'}[d.kind]||'Iluminação RGB'
   const detail=d.kind==='ram'?d.outputs.length+(d.outputs.length===1?' módulo reconhecido':' módulos reconhecidos'):d.outputs.length+(d.outputs.length===1?' canal disponível':' canais disponíveis')
   const failed=d.outputs.some(out=>failures[out.key])
   return `<div class="card" data-device-id="${escape(d.id)}" tabindex="0" onkeydown="if(event.key==='Enter')editor(${i})" onclick="if(event.target.tagName!=='INPUT')editor(${i})"><div class="row">${category}${toggle(enabled,'toggleDevice('+i+',this.checked)',escape(d.name))}</div>${art(d.kind,i)}<div class="row"><h3>${escape(d.name)}</h3>${icon(5)}</div><small>${escape(d.vendor)} · ${detail}</small><p>${failed?'Falha de comunicação':d.outputs.some(controlled)?'Em controle':'Reconhecido · controle desativado'}</p></div>`
  }).join('')+'</div>'
 }
 if(page===2)html='<button class="primary" onclick="rename(-1)">+ Novo perfil</button>'+state.profiles.map((a,i)=>`<div class="panel row"><div><h3>${escape(a.name)}</h3><p>${effects[a.e]} · ${a.b}%</p></div><div class="actions"><button onclick="rename(${i})">Renomear</button><button onclick="choose(${i})" class="${a===p?'active':''}">${a===p?'Ativo':'Ativar'}</button></div></div>`).join('')
 if(page===3)html='<p>Atalhos globais enquanto o aplicativo estiver aberto. A tecla mantém sua função original. O mute usa os dispositivos padrão de áudio do Windows.</p>'+['Próximo perfil','Alternar iluminação','Silenciar microfone','Silenciar saída de áudio'].map((a,i)=>`<div class="panel row"><h3>${a}</h3><div class="actions"><select aria-label="${a}" onchange="bindKey(${i},+this.value)">${options(['Desativado',...Array.from({length:12},(_,j)=>'F'+(j+1))],state.keys[i])}</select><button onclick="run(${i})">Executar</button></div></div>`).join('')
 if(page===3){
  html+=standardButtonsEditor()
  const supported=devices.filter(d=>[...RGBModel.nativeKeyboards,'corsair:dark-core-pro-se','corsair:dark-core-pro'].includes(d.id))
  if(supported.length)html='<div class="panel"><h2>Botões Corsair</h2><p>O botão de perfil do teclado e o botão abaixo da roda do mouse avançam o perfil global na ordem da lista. A atribuição é automática enquanto o FreeRGB controla a iluminação do periférico, inclusive com o aplicativo minimizado. Nos teclados compatíveis, o botão de iluminação aumenta o brilho global em 10 pontos percentuais e volta a 0 ao ultrapassar 100. O botão de tranca bloqueia ou libera as teclas Windows. Configure as cores do indicador no cartão do teclado.</p>'+supported.map(d=>{
   const matches=profileButtonStatus.filter(s=>s.source===d.id)
   const status=matches.find(s=>s.listening)||matches.find(s=>s.active)
   const message=status?.error?'Captura indisponível: '+status.error:status?.listening?'Pronto para trocar de perfil':'Aguardando controle de iluminação'
   return `<p><b>${escape(d.name)}</b> · ${escape(message)}${status?.listening?' · Pressões recebidas: '+matches.reduce((sum,s)=>sum+s.presses,0):''}</p>`
  }).join('')+'</div>'+html
 }
 if(page===4){
  html=`<div class="panel"><h2>Dispositivos deste computador</h2><p>A lista mostra apenas os controladores reconhecidos. RAM e placa-mãe precisam do PawnIO e de acesso como administrador. Perfis e ajustes de dispositivos desconectados ficam salvos e voltam quando eles forem detectados.</p><p role="status">${scanning?'Detectando dispositivos…':'Detecção automática ativa'}</p></div>`
  html+=devices.map((d,i)=>`<div class="panel"><h3>${escape(d.name)}</h3>${d.outputs.map((out,j)=>`<div class="row" style="margin-top:14px"><div><b>${escape(out.name)}</b>${failures[out.key]?'<p class="thermal-error">'+escape(failures[out.key])+'</p>':''}</div><div class="actions">${toggle(p.channels[out.id].enabled,'toggleChannel('+i+','+j+',this.checked)',escape(out.name))}<button onclick="editor(${i},${j})">Configurar</button></div></div>`).join('')}</div>`).join('')
 }
 if(page===2)html+='<div class="panel actions"><button onclick="document.querySelector(&quot;#import&quot;).click()">Importar perfis</button><input id="import" type="file" accept=".json" hidden onchange="importProfiles(this.files[0])"><button onclick="exportProfiles()">Exportar perfis</button></div>'
 if(page===4&&targets.length)html='<div class="panel row"><div><h3>Teste de iluminação</h3><p>Escolha uma saída e controle as cores sem editar o perfil.</p></div><button class="primary" '+(scanning?'disabled':'')+' onclick="testDialog()">Testar luzes</button></div>'+html
 if(page===4&&inventory.length)html+='<h2 class="bar">Diagnóstico</h2>'+inventory.map(x=>'<p class="panel">'+escape(x)+'</p>').join('')
 if(page===4)html=`<div class="panel row"><div><h2>Aparência</h2><p>Escolha um tema ou acompanhe automaticamente o sistema operacional.</p></div><label for="theme">Tema <select id="theme" onchange="FreeRGBTheme.set(this.value)">${[['system','Seguir o sistema'],['light','Claro'],['dark','Escuro']].map(([value,label])=>`<option value="${value}" ${FreeRGBTheme.preference===value?'selected':''}>${label}</option>`).join('')}</select></label></div>`+html
 if(page===4)html='<div class="panel"><h2>Atualizações</h2><p id="updateStatus" role="status"></p><p>As atualizações preservam seus perfis e ajustes. O FreeRGB restaura o controle das ventoinhas antes de reiniciar.</p></div>'+html
 $('section').innerHTML=html
 drawUpdate()
 if(page===5&&window.CoolingUI)CoolingUI.render()
}
function exportProfiles(){
 const url=URL.createObjectURL(new Blob([JSON.stringify({version:2,profiles:state.profiles})],{type:'application/json'}))
 const a=document.createElement('a')
 a.href=url;a.download='FreeRGB.json';a.click()
 setTimeout(()=>URL.revokeObjectURL(url),10000)
}
function decodeProfiles(text){return RGBModel.decode(text)}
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
  for(const item of incoming)RGBModel.ensure(item,devices)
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
function toggleDevice(i,on){
 const d=devices[i]
 p.devices[d.id].on=on
 if(on&&!d.outputs.some(out=>p.channels[out.id].enabled)){
  for(const out of d.outputs)p.channels[out.id].enabled=out.enabled
 }
 if(on&&!d.outputs.some(out=>p.channels[out.id].enabled&&p.channels[out.id].on)){
  for(const out of d.outputs)if(p.channels[out.id].enabled)p.channels[out.id].on=true
 }
 for(const out of d.outputs)delete failures[out.key]
 for(const out of d.outputs)p.channels[out.id].enabledSource='user'
 lastFrame=''
 draw()
}
function toggleChannel(i,j,on){
 const out=devices[i].outputs[j]
 p.channels[out.id].enabled=on
 p.channels[out.id].enabledSource='user'
 delete failures[out.key]
 lastFrame='';draw()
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
 <label>Saída<select id="testTarget">${options([...targets.map(key=>outputLabel(key)),'Todas as saídas disponíveis'],0)}</select></label>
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
function outputLabel(key){
 for(const d of devices){
  const out=d.outputs.find(out=>out.key===key)
  if(out)return d.name+' · '+out.name
 }
 return key
}
function setEffect(i,channel,value){
 edit.e=value
 if(i>=0&&channel<0)for(const out of devices[i].outputs)p.channels[out.id].e=-1
 save();editor(i,channel)
}
function editor(i,channel=-1){
 const global=i<0,d=devices[i],out=channel<0?null:d.outputs[channel]
 edit=global?p:out?p.channels[out.id]:p.devices[d.id]
 const label=global?'Iluminação global':d.name
 const inheritance=out?'Seguir iluminação do dispositivo':'Seguir iluminação global'
 show(label,`
  ${global?'':art(d.kind,i)+'<label>Canal<select aria-label="Canal"></select></label>'}
  ${out?'<div class="row" style="margin-bottom:18px"><span>Controlar este canal</span>'+toggle(out&&edit.enabled,"edit.enabled=this.checked;edit.enabledSource='user'",'Controlar este canal')+'</div>':''}
  Efeito<select aria-label="Efeito" onchange="setEffect(${i},${channel},+this.value-${global?0:1})">${options(global?effects:[inheritance,...effects],edit.e+(global?0:1))}</select>
  ${[1,2,4,5].includes(edit.e)?'<div class="row"><label for="effectColor">'+(edit.e===5?'Primeira cor':'Cor')+'</label><input id="effectColor" type="color" value="'+edit.color+'" oninput="edit.color=this.value;save()"></div>':''}
  ${edit.e===5?'<div class="row"><label for="effectColor2">Segunda cor</label><input id="effectColor2" type="color" value="'+edit.color2+'" oninput="edit.color2=this.value;save()"></div>':''}
  ${global?range(edit,'s','Velocidade'):range(edit,'b','Brilho relativo')}
  ${!global&&d.id==='corsair:virtuoso-se'?microphoneEditor():''}
  ${!global&&RGBModel.nativeKeyboards.includes(d.id)?keyboardEditor():''}
  <p style="margin-top:20px">Alterações salvas no perfil ${escape(p.name)}.</p><button class="primary" onclick="modal.close()">Concluir</button>`)
 if(!global){
  const select=$('dialog select')
  select.innerHTML=options(['Todo o dispositivo',...d.outputs.map(out=>out.name)],channel+1)
  select.onchange=()=>editor(i,+select.value-1)
 }
 refreshMicrophone()
 refreshKeyboard()
}
function keyboardEditor(){
 const value=p.devices[nativeKeyboard()?.id]?.windowsLock||RGBModel.windowsLock()
 return `<div class="panel"><h3>Trava da tecla Windows</h3><p>O botão de tranca bloqueia ou libera as teclas Windows deste teclado. O LED do botão indica o estado, mesmo com o brilho global em zero. Trocar de perfil mantém a trava; encerrar o controle libera as teclas Windows.</p><div class="row"><label for="windowsUnlocked">Windows liberado</label><input id="windowsUnlocked" type="color" value="${value.unlocked}" oninput="setKeyboardColor('unlocked',this.value)"></div><div class="row"><label for="windowsLocked">Windows bloqueado</label><input id="windowsLocked" type="color" value="${value.locked}" oninput="setKeyboardColor('locked',this.value)"></div><p id="windowsLockStatus" role="status">${keyboardStatus.locked?'Tecla Windows bloqueada':'Tecla Windows liberada'}</p><button id="windowsLockAction" onclick="setKeyboardLock(!keyboardStatus.locked)" ${keyboardStatus.active?'':'disabled'}>${keyboardStatus.locked?'Liberar tecla Windows':'Bloquear tecla Windows'}</button></div>`
}
function microphoneEditor(){
 const value=p.devices['corsair:virtuoso-se'].microphone
 return `<div class="panel"><div class="row"><h3>Indicador do microfone</h3>${toggle(value.enabled,"setMicrophone('enabled',this.checked)",'Indicador do microfone')}</div><p>A luz acompanha o estado de mute informado pelo Windows, inclusive quando você usa o botão físico. O indicador apenas lê esse estado. As cores são salvas neste perfil e têm brilho próprio, mesmo com a iluminação global apagada. Desative esta opção para apagar o indicador.</p><div class="row"><label for="micMuted">Mutado</label><input id="micMuted" type="color" value="${value.muted}" oninput="setMicrophone('muted',this.value)"></div><div class="row"><label for="micUnmuted">Desmutado</label><input id="micUnmuted" type="color" value="${value.unmuted}" oninput="setMicrophone('unmuted',this.value)"></div><p id="microphoneStatus" role="status">Aguardando leitura do microfone…</p><p>Mantenha o controle do canal do headset habilitado.</p></div>`
}
function effect(i,t,out){
 if(i<0)return effectValue(p,p.on?p.b/100:0,t,p.s)
 if(!devices[i])return effectValue(p,0,t,p.s)
 const d=devices[i],parent=p.devices[d.id]
 const channel=out?p.channels[out.id]:p.channels[(d.outputs.find(v=>p.channels[v.id].enabled)||d.outputs[0]).id]
 const source=channel.e>=0?channel:parent.e>=0?parent:p
 const brightness=p.on&&parent.on&&channel.on?p.b/100*parent.b/100*channel.b/100:0
 return effectValue(source,brightness,t,p.s)
}
function colorShiftDuration(speed){
 return speed<=50?7-(speed-1)*3/49:4-(speed-50)*2.5/50
}
function effectValue(source,b,t,speed=50){
 const e=source.e
 const now=t
 t*=speed/30
 if(e===2)b*=.55+.45*Math.sin(t)
 if(e===4)b*=Math.sin(t)>0?1:0
 const c=[1,3,5].map(j=>parseInt(source.color.slice(j,j+2),16))
 let h=t*35%360
 if(e===3||e===5){
  // Timed color transitions preserve their position when speed changes.
  const states=effectValue.transitions||(effectValue.transitions=new WeakMap())
  const key=e===3?'cycle':source.color+source.color2
  let state=states.get(source)
  if(!state||state.key!==key){state={key,last:now,phase:0,speed};states.set(source,state)}
  state.phase=(state.phase+Math.max(0,now-state.last)/colorShiftDuration(state.speed))%(e===3?6:2)
  state.last=now
  state.speed=speed
  if(e===3)h=(state.phase*60+180)%360
  else{
   const blend=state.phase<=1?state.phase:2-state.phase
   for(let i=0;i<3;i++)c[i]+=(parseInt(source.color2.slice(1+i*2,3+i*2),16)-c[i])*blend
  }
 }
 return {e,b,c,h}
}
function palette({e,b,c,h}){
 return Array.from({length:e===0?48:1},(_,i)=> (e===0||e===3?[0,4,2].map(n=>255*(1-Math.max(0,Math.min(1,Math.abs((n+(h+i*7.5)/60)%6-3)-1)))):c).map(x=>Math.round(x*b)))
}
function tick(){
 const t=performance.now()/1000
 document.querySelectorAll('main .art, dialog[open] .art').forEach(el=>{
 const {e,b,c,h}=effect(+el.dataset.id,t)
 const col=e===3?palette({e,b:1,c,h})[0]:c
 el.style.filter=(e===0?'hue-rotate('+h+'deg)':'grayscale(1)')+' brightness('+(.38+b*.76)+')'
 if(e!==0){
 const [r,g,blue]=col.map(v=>v/255)
 const matrix=[r,g,blue].map(v=>'0 0 '+v+' 0 0').join(' ')+' 0 0 0 1 0'
 el.style.filter+=' url("data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg"><filter id="c"><feColorMatrix values="'+matrix+'"/></filter></svg>')+'#c")'
 }else if(!b)el.style.filter='grayscale(1) brightness(.5)'
 })
 if(connected&&!scanning&&!discovery.pending&&!sending&&performance.now()>=nextSendAt){
 const frame={}
 for(let i=0;i<devices.length;i++)for(const out of devices[i].outputs)if(controlled(out))frame[out.key]=palette(effect(i,t,out))
 const current=trial
 if(current)for(const key of current.selected)frame[key]=[samples[current.i][1]]
 const json=JSON.stringify([frame,microphoneConfig(),keyboardConfig()])
 if(json!==lastFrame){
  sendFrame(frame,json,current)
 }
 }
 const smooth=v=>v.e===3||v.e===5
 const smoothColors=smooth(p)||Object.values(p.devices).some(smooth)||Object.values(p.channels).some(smooth)
 setTimeout(tick,smoothColors?Math.max(0,16-(performance.now()/1000-t)*1000):80)
}
// A slow device never stalls previews or queues obsolete animation frames.
async function sendFrame(frame,json,current){
  nextSendAt=performance.now()+50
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
    connected=false;targets=[];devices=[]
    discovery.retry()
    if(!modal.open)draw()
    toast('Falha de comunicação com o aplicativo.')
   }
  }finally{sending=false;nextSendAt=Math.max(nextSendAt,performance.now()+16)}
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
window.freeRGBShortcut=(i,key)=>{if(!modal.open&&Number.isInteger(i)&&i>=0&&i<4&&key>0&&state.keys[i]===key)run(i)}
window.freeRGBProfileButton=source=>{
 if(modal.open||scanning||trial)return
 const device=devices.find(d=>d.id===source)
 if(!device?.outputs.some(controlled))return
 run(0)
 lastFrame=''
 toast('Perfil: '+p.name)
}
window.freeRGBKeyboardBrightness=(count=1,source='corsair:k95-platinum')=>{
 if(!Number.isInteger(count)||count<1||count>64)return
 const keyboard=devices.find(d=>d.id===source&&RGBModel.nativeKeyboards.includes(d.id))
 if(!keyboard?.outputs.some(controlled))return
 for(let i=0;i<count;i++)p.b=RGBModel.nextBrightness(p.b)
 lastFrame='';save()
 const previousEdit=edit
 draw()
 if(modal.open)edit=previousEdit
 toast('Brilho global: '+p.b+'%')
}
async function refreshProfileButtons(){
 if(page!==3)return
 try{
  profileButtonStatus=await api('profile_button_status')
  const status=await api('standard_button_status')
  // Keep indices stable while the user is editing a device's association.
  if(['SELECT','INPUT'].includes(document.activeElement?.tagName))return
  const open=new Set([...document.querySelectorAll('details[data-hid-source][open]')].map(d=>d.dataset.hidSource))
  if(Array.isArray(status?.devices))standardButtonStatus=status
  if(page===3&&!modal.open){draw();for(const d of document.querySelectorAll('details[data-hid-source]'))d.open=open.has(d.dataset.hidSource)}
 }catch{}
}
function standardButtonsEditor(){
 const list=standardButtonStatus.devices
 const saved=state.buttons.filter(b=>!list.some(d=>d.source===b.source))
 const seen=standardButtonStatus.lastSeen,seenDevice=list.find(d=>d.source===seen?.[0])
 return '<div class="panel"><h2>Botões HID de outras marcas e modelos</h2><p>Associe botões laterais 4/5 do mouse ou teclas extras F13–F24 a uma ação. Funciona com dispositivos que enviam esses eventos padronizados, inclusive Corsair, Logitech, Razer, SteelSeries e HyperX. Cada associação vale somente para o dispositivo selecionado. Após associar ou reconectar, pressione e solte uma vez para preparar o botão; as próximas pressões executam a ação. A função original no Windows é preservada.</p><p>Botões proprietários de DPI, perfil, iluminação, trava e mute dependem de um protocolo específico. Esta associação não controla o áudio nem o LED desses botões.</p>'+(standardButtonStatus.error?'<p role="status">'+escape(standardButtonStatus.error)+'</p>':'')+(seenDevice?'<p role="status">Último botão detectado: '+escape(seenDevice.name)+' · '+escape(seen[1])+'</p>':'<p>Pressione um botão lateral ou uma tecla extra para identificar sua origem.</p>')+(!list.length?'<p>Nenhum dispositivo HID elegível detectado.</p>':'')+list.map((d,i)=>`<details data-hid-source="${escape(d.source)}"><summary>${escape(d.name)} · dispositivo ${i+1}${seen?.[0]===d.source?' · Último botão detectado':''}</summary>${d.controls.map((control,j)=>{
  const binding=state.buttons.find(b=>b.source===d.source&&b.control===control)
  return `<div class="row"><label for="hid-${i}-${j}">${control==='mouse4'?'Botão lateral 4':control==='mouse5'?'Botão lateral 5':escape(control)}</label><select id="hid-${i}-${j}" onchange="bindStandardButton(${i},${j},this.value)">${[['','Desativado'],['profile','Próximo perfil'],['brightness','Brilho +10%']].map(([action,label])=>`<option value="${action}" ${(binding?.action||'')===action?'selected':''}>${label}</option>`).join('')}</select></div>`
 }).join('')}</details>`).join('')+saved.map((b,i)=>`<p>Dispositivo desconectado · ${escape(b.control)} · ${b.action==='profile'?'Próximo perfil':'Brilho +10%'} <button onclick="removeStandardButton(${i})">Remover associação</button></p>`).join('')+'</div>'
}
function bindStandardButton(deviceIndex,controlIndex,action){
 const device=standardButtonStatus.devices[deviceIndex],control=device?.controls[controlIndex]
 if(!control)return
 const bindings=state.buttons.filter(b=>b.source!==device.source||b.control!==control)
 if(action)bindings.push({source:device.source,control,action})
 state.buttons=RGBModel.cleanButtons(bindings);save()
}
function removeStandardButton(index){
 const saved=state.buttons.filter(b=>!standardButtonStatus.devices.some(d=>d.source===b.source))
 state.buttons=state.buttons.filter(b=>b!==saved[index]);save();draw()
}
async function syncStandardButtons(){
 if(syncingButtons)return
 syncingButtons=true
 try{
  while(registeredButtons!==JSON.stringify(state.buttons)){
   const bindings=structuredClone(state.buttons),value=JSON.stringify(bindings)
   await api('standard_button_bindings',null,{bindings})
   registeredButtons=value
  }
 }catch{registeredButtons='';toast('Associações de botões indisponíveis')}
 finally{syncingButtons=false}
}
window.freeRGBStandardButton=async event=>{
 if(modal.open||scanning||trial||!Number.isSafeInteger(event?.id))return
 try{
  const binding=await api('standard_button_take',null,{id:event.id})
  if(modal.open||scanning||trial||!binding||!state.buttons.some(b=>b.source===binding.source&&b.control===binding.control&&b.action===binding.action))return
  if(binding.action==='profile')run(0)
  else if(binding.action==='brightness'){p.b=RGBModel.nextBrightness(p.b);lastFrame='';save();draw();toast('Brilho global: '+p.b+'%')}
 }catch{}
}
setInterval(refreshProfileButtons,1500)
setInterval(refreshMicrophone,1000)
setInterval(refreshKeyboard,1000)
const discovery=new DeviceDiscovery({
 scan:()=>api('scan'),
 changed:()=>api('devices_changed'),
 busy:()=>modal.open||sending,
 onBegin:()=>{scanning=true;generation++;if(!modal.open)draw()},
 onResult:result=>{
  devices=result.devices
  targets=devices.flatMap(d=>d.outputs.map(out=>out.key))
  inventory=result.inventory;failures={}
  for(const item of state.profiles)RGBModel.ensure(item,devices)
  save()
  connected=!!targets.length;lastFrame=''
 },
 onError:()=>{
  connected=false;targets=[];devices=[]
  inventory=['Não foi possível detectar os dispositivos. Uma nova tentativa será feita automaticamente.']
 },
 onEnd:()=>{scanning=false;lastFrame='';if(!modal.open)draw()}
})
draw();tick();syncShortcuts();discovery.start()
updater.check()
setInterval(()=>updater.check(),30*60*1000)
window.addEventListener('focus',()=>discovery.check())
window.addEventListener('beforeunload',()=>discovery.stop())
