// Independent controller so redraws, offline checks and repeated clicks share state.
class FreeRGBUpdater {
 constructor({invoke,changed=()=>{},notify=()=>{}}){
  this.invoke=invoke;this.changed=changed;this.notify=notify
  this.available=null;this.checking=false;this.installing=false;this.error='';this.checked=false
 }
 async check(){
  if(this.checking||this.installing)return
  this.checking=true
  try{this.available=await this.invoke('update_check');this.error='';this.checked=true}
  catch{this.available=null;this.error='Não foi possível verificar atualizações. Uma nova tentativa será feita automaticamente.'}
  finally{this.checking=false;this.changed()}
 }
 async install(){
  if(!this.available||this.installing||this.checking)return
  this.installing=true;this.error='';this.changed()
  try{await this.invoke('update_install')}
  catch(error){this.installing=false;this.error='Não foi possível atualizar: '+String(error);this.notify(this.error);this.changed()}
 }
}
if(typeof module!=='undefined')module.exports=FreeRGBUpdater
