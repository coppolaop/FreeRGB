window.FreeRGBTheme=(()=>{
 const key='freeRGBTheme',valid=['system','light','dark']
 const system=window.matchMedia('(prefers-color-scheme: dark)')
 let preference='system'
 try{const saved=localStorage.getItem(key);if(valid.includes(saved))preference=saved}catch{}
 function apply(){
  document.documentElement.dataset.theme=preference==='system'?(system.matches?'dark':'light'):preference
 }
 function set(value){
  if(!valid.includes(value))return
  preference=value
  apply()
  try{localStorage.setItem(key,value)}catch{}
 }
 system.addEventListener('change',apply)
 apply()
 return {set,get preference(){return preference}}
})()
