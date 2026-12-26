const repeat=(n,f)=>Array.from({length:n},(_,i)=>f(i)).join('')
const rect=(x,y,w,h,fill='#15161e',r=4)=>`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}"/>`
const circle=(r,c,x=0,y=0)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${c}"/>`
let serial=0
function art(type,id){
 const k='a'+serial++,metal='url(#'+k+'m)',rgb='url(#'+k+'r)',hub='url(#'+k+'h)'
 const group=(t,s)=>`<g transform="${t}">${s}</g>`
 const fan=(x,y,s,angle=0)=>group(`translate(${x} ${y}) scale(${s})`,
 rect(-101,-97,202,204,'#070811',16)+rect(-101,-101,202,202,metal,16)+
 repeat(4,i=>group('rotate('+i*90+')',rect(-96,-96,31,31,'#101117',8)+circle(7,'#454653',-82,-82)+circle(5,'#05050b',-82,-82)))+
 circle(97,'#070712')+group('rotate('+angle+')',
 repeat(120,i=>group('rotate('+i*3+')',`<path d="M0 0L-4 -94L4 -94Z" fill="hsl(${i*3+182},100%,62%)"/>`))+
 circle(92,'#09091a')+circle(89,'#ffffff55')+
 repeat(120,i=>group('rotate('+i*3+')',`<path d="M0 0L-5 -88L5 -88Z" fill="hsl(${i*3+182},100%,60%)"/>`))+
 circle(89,'url(#'+k+'v)')+
 repeat(9,i=>group('rotate('+i*40+')','<path d="M-17 -17Q-58 -59 -16 -86 Q8 -90 36 -79 Q-7 -65 9 -21Z" fill="url(#'+k+'b)" stroke="#ffffff60" stroke-width=".7"/>')))+
 circle(30,'#ffffff85')+circle(28,'#10101c')+circle(26,hub)+'<path d="M-10 11L-2 -11H12L9 -5H2L0 0H7L5 5H-2L-4 11Z" fill="#ddddea"/>')
 let shape='',box='0 0 260 140'
 if(type==='hero'){
 box='0 0 680 320'
 shape=group('translate(28 78) skewY(-6) skewX(5)',repeat(3,i=>group('translate('+ (105+i*208)+' 107)',circle(101,['#884aff','#009aff','#fa3998'][i]).replace('<circle','<circle filter="url(#'+k+'g)"')+fan(0,0,1,i*62))))
 }else if(type==='fan')shape=fan(130,70,.62)
 else if(type==='fans')shape=id===9?fan(76,70,.52)+fan(184,70,.52,75):repeat(3,i=>fan(52+i*77,75-i*5,.43,i*65))
 else if(type==='gpu')shape=group('translate(10 45) skewY(-7)',rect(-6,-6,9,91,metal)+rect(30,72,90,8,'#bd9952')+rect(0,0,239,73,metal,8)+rect(18,-4,196,5,rgb)+repeat(3,i=>fan(41+i*78,36,.34,i*65)))
 else if(type==='ram')shape=repeat(4,i=>group('translate('+(20+i*24)+' '+(46+i*12)+') skewY(-13)',rect(0,0,153,41,metal)+rect(1,0,151,9,rgb)+rect(4,40,145,3,'#b99154')+rect(36,15,81,20)+ '<text x="46" y="28" font-size="9" fill="white" letter-spacing="1">VENGEANCE</text>'))
 else if(type==='board')shape=group('translate(54 15) skewY(-5)',rect(0,0,150,122,metal)+repeat(18,i=>rect(7+i*8,6,1,108,'#4b4c55'))+rect(1,3,34,52,'#22232a')+rect(39,8,46,45,'#76767a')+rect(43,12,38,37)+repeat(4,i=>rect(94+i*9,4,6,65,i%2?'#404049':'#111'))+repeat(3,i=>rect(8,63+i*20,85,6,i?'#12121a':'#777'))+rect(99,76,44,36,metal)+rect(101,83,39,4,rgb)+rect(2,112,86,4,rgb))
 else if(type==='cooler')shape=fan(66,59,.49)+fan(168,59,.49)+'<path d="M22 90Q64 161 200 108M32 90Q70 147 200 99" fill="none" stroke="#161620" stroke-width="7"/>'+rect(174,68,68,66,metal,15)+rect(181,75,54,52,rgb,13)+rect(185,79,46,44,hub,10)
 else if(type==='keyboard')shape=group('translate(4 47) skewY(-7) skewX(7)',rect(0,0,240,86,metal)+rect(5,4,230,2,rgb)+rect(5,14,230,62,rgb)+repeat(100,i=>rect(5+i%20*11.5,14+12.4*Math.floor(i/20),10.6,11.5,'#12121b',1))+rect(57,64,70,11))
 else if(type==='mouse')shape=group('translate(130 69) rotate(24)',rect(-42,-62,84,127,metal,38)+rect(-37,-55,74,115,rgb,34)+rect(-34,-56,68,112,hub,30)+rect(-2,-60,4,55)+rect(-5,-44,10,25,rgb)+circle(9,rgb,0,26))
 else if(type==='headset')shape='<path d="M75 89V65A55 53 0 0 1 185 65V89" stroke="#252530" stroke-width="14" fill="none"/>'+repeat(2,i=>group('translate('+(73+i*114)+' 94) rotate('+(i?-15:15)+')',rect(-26,-35,52,73,metal,18)+circle(23,rgb)+circle(20,hub)))
 else shape=rect(64,18,132,105,metal,20)+rect(74,28,112,85,rgb,15)+rect(79,33,102,75,hub,12)+circle(18,rgb,130,69)
 return `<svg class="art" data-id="${id}" viewBox="${box}" aria-hidden="true"><defs>
 <linearGradient id="${k}m" x2=".6" y2="1"><stop stop-color="#565962"/><stop offset=".34" stop-color="#191b25"/><stop offset=".76" stop-color="#33343d"/><stop offset="1" stop-color="#0c0d14"/></linearGradient>
 <linearGradient id="${k}r">${repeat(8,i=>`<stop offset="${i/7}" stop-color="hsl(${180+i*38},100%,62%)"/>`)}</linearGradient>
 <radialGradient id="${k}h" cx=".25" cy=".15" r=".9"><stop stop-color="#515363"/><stop offset="1" stop-color="#10111a"/></radialGradient>
 <radialGradient id="${k}v"><stop stop-color="white"/><stop offset=".42" stop-color="white" stop-opacity=".5"/><stop offset=".78" stop-color="#080421" stop-opacity=".38"/><stop offset="1" stop-color="white" stop-opacity=".3"/></radialGradient>
 <linearGradient id="${k}b" x2="1" y2=".4"><stop stop-color="#181233" stop-opacity=".75"/><stop offset=".6" stop-color="white" stop-opacity=".1"/><stop offset="1" stop-color="white" stop-opacity=".55"/></linearGradient>
 <filter id="${k}g" x="-60%" y="-60%" width="220%" height="220%"><feGaussianBlur stdDeviation="31"/></filter></defs>${shape}</svg>`
}
