(function(root){
 const presets={liquid:[[25,35],[30,40],[35,55],[40,75],[45,100],[55,100],[60,100]],gpu:[[30,30],[50,40],[65,60],[75,80],[85,100]],cpu:[[30,35],[50,45],[65,65],[80,90],[90,100]]}
 function kind(id,source='recommended'){return source==='hydro.liquid'||source==='recommended'&&id.startsWith('hydro.')?'liquid':source.startsWith('gpu.')||source==='recommended'&&id.startsWith('gpu.')?'gpu':'cpu'}
 function curve(id,source){return presets[kind(id,source)].map(([temperature,duty])=>({temperature,duty}))}
 function parse(text){
  const lines=text.trim().split(/\r?\n/).filter(x=>x.trim())
  if(lines.length<2||lines.length>7)throw Error('Use de 2 a 7 pontos na curva.')
  const points=lines.map(line=>{const pair=line.trim().split(/\s*[:;]\s*/);if(pair.length!==2||pair.some(x=>!x.trim()))throw Error('Use temperatura:velocidade, um ponto por linha.');return {temperature:Number(pair[0].replace(',','.')),duty:Number(pair[1].replace(',','.'))}})
  if(points.some(p=>!Number.isFinite(p.temperature)||!Number.isFinite(p.duty)||p.temperature<0||p.temperature>120||p.duty<30||p.duty>100))throw Error('Temperatura entre 0 e 120°C e velocidade entre 30 e 100%.')
  if(points.some((p,i)=>i&&(p.temperature<=points[i-1].temperature||p.duty<points[i-1].duty)))throw Error('As temperaturas devem crescer e a velocidade não pode diminuir.')
  return points
 }
 const model={kind,curve,parse};if(typeof module!=='undefined')module.exports=model;else root.CoolingModel=model
})(typeof window!=='undefined'?window:globalThis)
