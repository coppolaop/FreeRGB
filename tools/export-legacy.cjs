// One-off access to the former FreeRGB origin. No profile data reaches Node.
const http = require('node:http')
const html = `<!doctype html><meta charset="utf-8"><title>FreeRGB</title>
<h1>FreeRGB · Migração</h1>
<p id="message">Nenhum perfil salvo neste navegador.</p>
<a hidden download="FreeRGB.json">Baixar perfis do FreeRGB</a>
<script>
const data=JSON.parse(localStorage.freeRGB||'null')
if(data?.profiles?.length){
 const link=document.querySelector('a')
 document.querySelector('p').textContent='Perfis encontrados: '+data.profiles.length
 link.href=URL.createObjectURL(new Blob([JSON.stringify({profiles:data.profiles})],{type:'application/json'}))
 link.hidden=false
}
</script>`
const server=http.createServer((req,res)=>{
 if(req.headers.host!=='127.0.0.1:8765'||req.url!=='/'||req.method!=='GET'){
  res.writeHead(404).end()
  return
 }
 res.writeHead(200,{'Content-Type':'text/html; charset=utf-8','X-Frame-Options':'DENY','Cache-Control':'no-store'})
 res.end(html)
 server.close()
})
server.listen(8765,'127.0.0.1',()=>console.log('Abra http://127.0.0.1:8765/ no navegador antigo em até 2 minutos.'))
setTimeout(()=>server.close(),120000).unref()
