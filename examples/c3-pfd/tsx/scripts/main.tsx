import {supports} from "@embedts/sdk/device";
import {signal,computed} from "@embedts/sdk/view";
import {open,Screen,rgb} from "@embedts/sdk/display";
const white=rgb("#f4f8ff"),green=rgb("#22e088"),gold=rgb("#f8cc00");
const blue=rgb("#30c8f8"),red=rgb("#f84848"),muted=rgb("#91aaca");
const bg=rgb("#080e17"),card=rgb("#111f31"),ink=rgb("#04080d");
function n(x:number):number{return x<0?-Math.floor(-x+0.5):Math.floor(x+0.5);}
function angle(x:number):string{return `${x<0?"-":"+"}${Math.floor(Math.abs(x)/10)}.${Math.abs(x)%10}°`;}
function px(x:number,y:number,sn:number,cs:number,base:number):number{return 120+n(x*cs+(y+base)*sn);}
function py(x:number,y:number,sn:number,cs:number,base:number):number{return 114+n((y+base)*cs-x*sn);}
// These points depend only on the design, never on the current attitude.
const arcX:number[]=Array.from({length:25},(_,i)=>120+n(66*Math.sin((i-12)*5*3.141592653589793/180)));
const arcY:number[]=Array.from({length:25},(_,i)=>104-n(66*Math.cos((i-12)*5*3.141592653589793/180)));
const markX:number[]=Array.from({length:25},(_,i)=>120+n((i%6===0?59:62)*Math.sin((i-12)*5*3.141592653589793/180)));
const markY:number[]=Array.from({length:25},(_,i)=>104-n((i%6===0?59:62)*Math.cos((i-12)*5*3.141592653589793/180)));
const dialX:number[]=Array.from({length:33},(_,i)=>141+n(15*Math.cos((135+270*i/32)*3.141592653589793/180)));
const dialY:number[]=Array.from({length:33},(_,i)=>270+n(15*Math.sin((135+270*i/32)*3.141592653589793/180)));
function horizon(s:Screen,roll:number,pitch:number,slip:number,vec:boolean,warn:boolean,i:number):void {
 const rad=3.141592653589793/180, a=roll*rad, sn=Math.sin(a),cs=Math.cos(a),base=pitch*2.45;
 const lc=vec?green:white;
 <canvas screen={s}><rect x={42} y={28} width={156} height={172} fill={vec?rgb("#05090e"):rgb("#146cc4")}/></canvas>;
 const x=px(-360,0,sn,cs,base),y=py(-360,0,sn,cs,base),u=px(360,0,sn,cs,base),v=py(360,0,sn,cs,base);
 if(!vec)s.fillTriangle(x,y,u,v,px(0,420,sn,cs,base),py(0,420,sn,cs,base),"#854c1e");
 s.line(x,y,u,v,lc);s.line(x,y+1,u,v+1,lc);
 for(let d=-6;d<=6;d++){
  if(d===0)continue;
  const major=d%2===0,half=major?24:11,ly=-12.25*d;
  const x0=px(-half,ly,sn,cs,base),y0=py(-half,ly,sn,cs,base),x1=px(half,ly,sn,cs,base),y1=py(half,ly,sn,cs,base);
  if(Math.min(y0,y1)<55||Math.max(y0,y1)>171)continue;
  if(d>0)s.line(x0,y0,x1,y1,lc);
  else for(let j=-half;j<half;j+=7){
    const l=Math.min(j+4,half);
    s.line(px(j,ly,sn,cs,base),py(j,ly,sn,cs,base),px(l,ly,sn,cs,base),py(l,ly,sn,cs,base),lc);
  }
  if(major){
    for(let j=-half;j<=half;j+=half*2){
      const h=ly+(d>0?4.5:-4.5);
      s.line(px(j,ly,sn,cs,base),py(j,ly,sn,cs,base),px(j,h,sn,cs,base),py(j,h,sn,cs,base),lc);
    }
    s.text(px(34,ly,sn,cs,base)-6,py(34,ly,sn,cs,base)-6,`${Math.abs(d)*5}`,{fontSize:10,color:lc});
  }
 }
 for(let j=0;j<24;j++){
   s.line(arcX[j]!,arcY[j]!,arcX[j+1]!,arcY[j+1]!,vec?rgb("#1a5a3a"):rgb("#94c6ed"));
 }
 for(let j=-60;j<=60;j+=5){
   if(j%30!==0&&Math.abs(j)!==45&&Math.abs(j)!==10&&Math.abs(j)!==20)continue;
   const index=(j+60)/5;
   s.line(arcX[index]!,arcY[index]!,markX[index]!,markY[index]!,j===0?gold:Math.abs(j)>=45?red:lc);
 }
 const bx=120+n(57*sn),by=104-n(57*cs);
 s.fillTriangle(bx+n(5*sn),by+n(-5*cs),bx+n(-5*cs-3*sn),by+n(-5*sn+3*cs),bx+n(5*cs-3*sn),by+n(5*sn+3*cs),gold);
 for(let j=5;j<8;j++){
  s.line(bx+n((slip-5)*cs-j*sn),by+n((slip-5)*sn+j*cs),bx+n((slip+5)*cs-j*sn),by+n((slip+5)*sn+j*cs),white);
 }
 for(let b=1;b>=0;b--){
  const c=b===1?ink:gold;
  <canvas screen={s}>
    <rect x={86-b} y={113-b} width={23+2*b} height={3+2*b} fill={c}/>
    <rect x={131-b} y={113-b} width={23+2*b} height={3+2*b} fill={c}/>
    <rect x={106-b} y={113-b} width={3+2*b} height={8+2*b} fill={c}/>
    <rect x={131-b} y={113-b} width={3+2*b} height={8+2*b} fill={c}/>
    <rect x={117-b} y={111-b} width={6+2*b} height={6+2*b} fill={c}/>
  </canvas>;
 }
 if(warn&&i%16<11){
  const dir=pitch>=0?1:-1;
  for(let j=0;j<10;j++){if(j>=3&&j<7)continue;const y0=114+(j-52)*dir;
    s.line(108,y0,120,y0+dir*10,red);s.line(120,y0+dir*10,132,y0,red);}
 }
}
const airspeed=signal(0);
const altitude=signal(0);
const climb=signal(0);
const climbWhole=signal(0);
const climbTenths=signal(0);
const speedText=computed(()=>`${airspeed.get()}`);
const groundText=computed(()=>`GS ${airspeed.get()-3}`);
const altitudeText=computed(()=>`${altitude.get()}`);
const climbText=computed(()=>`${climb.get()>=0?"+":"-"}${climbWhole.get()}.${climbTenths.get()}`);
function tape(s:Screen,right:boolean,val:number,vsi:number):void{
 const x=right?198:0,step=right?10:5,col=val<25?red:white;
 <canvas screen={s}>
  <rect x={x} y={28} width={42} height={172} fill="#0c1624"/>
  <text x={x+3} y={33} text={right?"ALT":"IAS"} fontSize={10} color={blue}/>
  <text x={x+27} y={33} text={right?"M":"KT"} fontSize={10} color={muted}/>
 </canvas>;
 for(let j=-6;j<=6;j++){
  const num=(Math.floor(val/step)+j)*step,y=114-n((num-val)*11.5/step);
  if(num<0||y<55||y>173)continue;
  const major=num%(step*2)===0,w=major?9:5;
  s.fillRect(right?x+1:x+41-w,y,w,1,major?rgb("#c8daf0"):rgb("#4a627d"));
  if(major&&Math.abs(y-114)>16)s.text(x+(right?11:num>=100?9:15),y-6,`${num}`,{fontSize:10,color:muted});
 }
 <canvas screen={s}>
  <rect x={x+1} y={100} width={40} height={28} radius={4} fill={col}/>
  <rect x={x+2} y={101} width={38} height={26} radius={3} fill={ink}/>
  <text x={x+(val>=100?5:10)} y={103} fontSize={18} color={col} text={right?altitudeText.get():speedText.get()}/>
 </canvas>;
 if(right){
  const h=n(Math.abs(vsi)*0.52),c=vsi>=0?green:gold;
  s.fillRect(235,61,4,106,"#24354a");
  if(h>0)s.fillRect(235,vsi>=0?114-h:114,4,h,c);
  s.text(205,181,climbText.get(),{fontSize:12,color:c});
 }else s.text(4,182,groundText.get(),{fontSize:10,color:muted});
}
function dir(j:number):string{return j===0?"N":j===1?"NE":j===2?"E":j===3?"SE":j===4?"S":j===5?"SW":j===6?"W":"NW";}
function tile(s:Screen,x:number,y:number,key:string,val:string,c:number):void{
 <canvas screen={s}>
  <rect x={x} y={y} width={74} height={40} radius={5} fill={card}/>
  <text x={x+6} y={y+4} text={key} fontSize={10} color={muted}/>
  <text x={x+6} y={y+17} text={val} fontSize={16} color={c}/>
 </canvas>;
}
function wave(m:number,isRoll:boolean):number{
 if(m<0)return 256;
 const t=m/10;
 return 256-n(isRoll?58*Math.sin(t*2.2)*24/75:29*Math.cos(t*1.8)*24/45);
}
function chart(s:Screen,i:number):void{
 <canvas screen={s}>
  <rect x={5} y={205} width={230} height={84} radius={6} fill={card}/>
  <text x={12} y={211} fontSize={10} color={muted} text="ATTITUDE TRACE"/>
  <text x={135} y={211} fontSize={10} color={blue} text="ROLL"/>
  <text x={184} y={211} fontSize={10} color={gold} text="PITCH"/>
 </canvas>;
 for(let j=0;j<3;j++)s.fillRect(12,239+j*17,216,1,"#263850");
 const first=Math.floor(i/2)*2-62;
 let lastRoll=wave(first,true),lastPitch=wave(first,false);
 for(let j=0;j<31;j++){
  const m=first+(j+1)*2,roll=wave(m,true),pitch=wave(m,false);
  s.line(12+j*7,lastRoll,19+j*7,roll,blue);
  s.line(12+j*7,lastPitch,19+j*7,pitch,gold);
  lastRoll=roll;lastPitch=pitch;
 }
}
function rates(s:Screen,thr:number,bat:number,bc:number,volts:string):void{
 <canvas screen={s}>
  <rect x={4} y={248} width={112} height={42} radius={5} fill={card}/>
  <rect x={120} y={248} width={114} height={42} radius={5} fill={card}/>
 </canvas>;
 for(let j=0;j<2;j++){
  const y=251+19*j,c=j===0?gold:bc;
  <canvas screen={s}>
   <text x={10} y={y} text={j===0?"THR":"BAT"} fontSize={10} color={muted}/>
   <text x={76} y={y} text={j===0?`${thr}%`:volts} fontSize={10} color={c}/>
   <rect x={10} y={y+13} width={99} height={3} fill="#293e56"/>
   <rect x={10} y={y+13} width={j===0?thr:bat} height={3} fill={c}/>
  </canvas>;
 }
 for(let j=0;j<32;j++){
  s.line(dialX[j]!,dialY[j]!,dialX[j+1]!,dialY[j+1]!,j*100<32*thr?blue:rgb("#31465b"));
 }
 s.text(134,264,`${thr}`,{fontSize:10,color:white});
 for(let j=0;j<3;j++){
  const y=252+j*12;
  <canvas screen={s}>
    <rect x={165} y={y+3} width={6} height={6} radius={3} fill={j===0?green:j===1?blue:bc}/>
    <text x={177} y={y} text={j===0?"GPS 14":j===1?"IMU OK":"RF -62"} fontSize={10} color={white}/>
  </canvas>;
 }
}
// Cache the display strings across frames. The display lease still
// owns every pixel, including the labels layered over the attitude plot.
const headingDegrees=signal(0);
const batteryPercent=signal(0);
const voltageTenths=signal(0);
const voltageWhole=signal(0);
const headingText=computed(() =>
 `${headingDegrees.get()<10?"00":headingDegrees.get()<100?"0":""}${headingDegrees.get()}°`);
const batteryText=computed(() => `${batteryPercent.get()}%`);
const voltageText=computed(() => `${voltageWhole.get()}.${voltageTenths.get()}V`);
// Private to the PFD host. A normal display v1 owner receives all panels.
// Keep dependency reads before writes. Each batch starts with a full set.
const lastRoll=signal(0),lastPitch=signal(0),lastSlip=signal(0);
const lastWarning=signal(false),lastBlink=signal(false);
const lastG=signal(0),lastThrottle=signal(0);
function draw(s:Screen,k:number,i:number,panels:boolean,retainRates:boolean):void{
 const t=i/10;
 let roll=18*Math.sin(t*0.85),pitch=2+7*Math.sin(t*0.55),hdg=n(270+t*6)%360;
 let ias=n(64+5*Math.sin(t*0.4)),alt=n(148+18*Math.sin(t*0.25)),vsi=n(28*Math.cos(t*0.25));
 let slip=n(2*Math.sin(t*1.1)),thr=72,bat=86,g=100+n(22*Math.abs(Math.sin(t*0.85)));
 if(k===1){
  roll=58*Math.sin(t*2.2);pitch=29*Math.cos(t*1.8);hdg=n(t*36)%360;
  ias=n(86+32*Math.sin(t*1.4));alt=n(220+65*Math.sin(t));vsi=n(74*Math.cos(t));
  slip=n(5.76*Math.sin(t*3));thr=n(56+38*Math.sin(t*1.3));g=110+n(210*Math.abs(Math.sin(t*2.2)));
 }else if(k===2){
  roll=48+4.5*Math.sin(3*t);pitch=32+3*Math.cos(2.4*t);hdg=274;ias=n(18+2*Math.sin(t*2));alt=148;vsi=-42;slip=0;bat=14;g=260;
 }else if(k===4){
  roll=0;pitch=0;hdg=274;ias=62+Math.floor(i/12)%3;alt=150+Math.floor(i/12)%2;vsi=0;slip=0;g=100;
 }
 const warn=Math.abs(roll)>=45||Math.abs(pitch)>=28||bat<=20,bc=bat<=20?red:green;
 const full=!panels||i===0;
 const blink=warn&&i%16<11;
 const motion=roll!==lastRoll.get()||pitch!==lastPitch.get();
 const speedChanged=full||ias!==airspeed.get();
 const altitudeChanged=full||alt!==altitude.get()||vsi!==climb.get();
 const headingChanged=full||hdg!==headingDegrees.get()||warn!==lastWarning.get()||bat!==batteryPercent.get();
 const powerChanged=full||bat!==batteryPercent.get()||thr!==lastThrottle.get();
 const instrumentsChanged=full||(k===1?i%2===0:powerChanged||motion||g!==lastG.get());
 const footerChanged=full||bat!==batteryPercent.get();
 if(full||motion||slip!==lastSlip.get()||warn!==lastWarning.get()||blink!==lastBlink.get()){
  horizon(s,roll,pitch,slip,k===3,warn,i);
 }
 lastRoll.set(roll);lastPitch.set(pitch);lastSlip.set(slip);
 lastWarning.set(warn);lastBlink.set(blink);lastThrottle.set(thr);lastG.set(g);
 airspeed.set(ias);altitude.set(alt);climb.set(vsi);
 climbWhole.set(Math.floor(Math.abs(vsi)/10));climbTenths.set(Math.abs(vsi)%10);
 if(speedChanged)tape(s,false,ias,vsi);
 if(altitudeChanged)tape(s,true,alt,vsi);
 headingDegrees.set(hdg);
 batteryPercent.set(bat);
 if(headingChanged){
  const idx=n(hdg/45),heading=headingText.get();
  <canvas screen={s}>
   <rect x={0} y={0} width={240} height={28} fill={bg}/>
   <rect x={4} y={5} width={44} height={18} radius={4} fill={warn?red:k===1?gold:k===4?blue:green}/>
   <text x={9} y={8} fontSize={10} color={warn?white:ink} text={warn?"WARN":k===1?"ACRO":k===4?"HOLD":"STAB"}/>
   <text x={65} y={8} fontSize={10} color={muted} text={dir((idx+7)%8)}/>
   <text x={148} y={8} fontSize={10} color={muted} text={dir((idx+1)%8)}/>
   <rect x={85} y={2} width={56} height={24} radius={5} fill="#183047"/>
   <text x={95} y={4} fontSize={16} color={blue} text={heading}/>
   <rect x={173} y={11} width={6} height={6} radius={3} fill={green}/>
   <text x={184} y={8} fontSize={10} color={bc} text={batteryText.get()}/>
   <rect x={214} y={10} width={22} height={8} fill="#26384c"/>
   <rect x={215} y={11} width={Math.floor(bat/5)} height={6} fill={bc}/>
  </canvas>;
 }
 const v=102+n(bat*0.24);
 voltageWhole.set(Math.floor(v/10));
 voltageTenths.set(v%10);
 if(instrumentsChanged){
  <canvas screen={s}><rect x={0} y={200} width={240} height={94} fill={bg}/></canvas>;
  const volts=voltageText.get();
  if(k===1)chart(s,i);
  else{
   tile(s,4,204,"ROLL",angle(n(roll*10)),white);
   tile(s,82,204,"PITCH",angle(n(pitch*10)),white);
   tile(s,160,204,"G-LOAD",`${Math.floor(g/100)}.${g%100<10?"0":""}${g%100}G`,g>220?gold:blue);
   if(k===2){
    tile(s,4,248,"THR",`${thr}%`,gold);
    tile(s,82,248,"BATTERY",volts,bc);
    tile(s,160,248,"GPS / RF","14 SAT",green);
   }else if(!retainRates||powerChanged)rates(s,thr,bat,bc,volts);
  }
 }
 if(footerChanged){
  <canvas screen={s}>
   <rect x={0} y={294} width={240} height={26} fill={ink}/>
   <text x={6} y={301} fontSize={10} color={green} text="GPS 14 SAT"/>
   <text x={83} y={301} fontSize={10} color={blue} text="LINK 98%"/>
   <text x={148} y={301} fontSize={10} color={muted} text={voltageText.get()}/>
   <text x={201} y={301} fontSize={10} color={gold} text="03:42"/>
  </canvas>;
 }
}
export async function main():Promise<void>{
 const s=open();
 try{
  while(true){
   const panels=await supports("pfd.panels",1);
   const retainRates=await supports("pfd.rates",1);
   for(let k=0;k<6;k++){
    for(let i=0;i<48;i++){
     s.begin(bg);
     draw(s,k,i,panels,panels&&retainRates);
     await s.present();
    }
   }
  }
 }finally{s.close();}
}
