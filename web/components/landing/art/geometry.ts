import { clamp, round2, type DrawGlyph } from "./particles";
const TAU=2*Math.PI;
type WirePlacement = [number,number,number,number,number,number];
// Parametric vector studies. Kept as separate SVG groups for depth and parallax.
export function wire(kind: number,n=13){
 let out=''
 for(let i=0;i<n;i++){
  const t=i/(n-1),v=t-.5
  if(kind===0)out+='<rect x="-35" y="-35" width="70" height="70" rx="15" transform="translate('+round2(v*34)+' '+round2(-v*36)+') rotate('+round2(16*v)+') skewY(-11)"/>'
  if(kind===1)out+='<ellipse cx="'+round2(32*Math.cos(t*TAU))+'" cy="'+round2(26*Math.sin(t*TAU))+'" rx="14" ry="20"/>'
  if(kind===2)out+='<ellipse rx="'+round2(14+32*t)+'" ry="46" transform="rotate('+round2(v*33)+')"/>'
  if(kind===3)out+='<rect x="-33" y="-33" width="66" height="66" rx="13" transform="rotate('+round2(t*76)+') scale('+round2(1.19-.38*t)+')"/>'
  if(kind===4)out+='<circle cx="'+round2(v*35)+'" r="'+round2(33+5*Math.cos(v*4))+'"/>'
 }
 return out
}
export function locations(w: number,h: number): WirePlacement[]{
 const k=Math.min(1,h/425,w/1250),m=w<780,x=w/2,s=Math.min(w*.60,h*.778)
 const span=Math.min(w*.35,Math.max(s*1.32,w*.24),625)
 if(m)return [[0,w*.096,h*.23,w*.115,-15,10],[1,w*.904,h*.67,w*.136,24,22],[2,w*.167,h*.83,w*.066,50,5],[3,w*.799,h*.105,w*.066,5,5]]
 return [[0,x-span,h*.325,132*k,-14,12],[1,x+span,h*.596,149*k,30,30],[2,x-span*.68,h*.774,66*k,-36,9],[3,x+span*.65,h*.173,59*k,9,7]]
}
export function wireTransform(p: WirePlacement,i: number,t: number,progress: number,mx=0,my=0){
 const [kind,x,y,size,angle,n]=p
 const z=[1.04,1.4,.62,.82][i],sign=x>0&&i%2?1:-1
 let u=x+Math.sin(t*.56+i*2)*Math.min(16,size*.185)*z+mx*18*z+sign*progress*size*2
 let v=y+Math.sin(t*.72+i*3)*Math.min(16,size*.185)*z+my*16*z-progress*size*.57
 const r=angle+Math.sin(t*.48+i*2.5)*8+progress*sign*65+mx*7
 return 'translate('+round2(u)+' '+round2(v)+') rotate('+round2(r)+') scale('+round2(size/110)+')'
}
// Interpolate a pile of browser tabs, a toroidal set of paths, and a globe of verification passes.
export function renderEngine(g: CanvasRenderingContext2D,w: number,h: number,progress: number,t: number,number: DrawGlyph){
 const r=Math.min(.36*h,.20*w), n=29, cx=w/2,cy=h/2
 const smooth=(x: number)=>{x=clamp(x);return x*x*(3-2*x)}
 const move=smooth((progress-.18)/.26),verify=smooth((progress-.56)/.26)
 
 const portal=Math.max(r*1.32,Math.min(w*.45,490)-46)
 // A dotted input and output trace behind the live wireframe.
 g.lineWidth=.8
 for(const sign of [-1,1]){
  const travel=sign<0?1:-1
  const free=Math.max(0,portal-1.14*r)
  const ys=(a: number)=>Math.sin(a*Math.PI)*Math.sin(a*4+t*.6+sign)*r*.1
  for(let j=0;j<4;j++){
   g.beginPath()
   for(let i=0;i<=50;i++){
    const a=i/50
    g.lineTo(cx+sign*(portal-a*free),cy+(j-1.5)*ys(a))
   }
   g.strokeStyle='rgba(0,0,0,.085)';g.stroke()
  }
  for(let j=0;j<Math.min(14,Math.floor(free/13));j++){
   const a=((t*.19*travel+j*.137)%1+1)%1
   const x=cx+sign*(portal-a*free),y=cy+(j%4-1.5)*ys(a)
   number(Math.floor(t*(1.56+.067*j)+j*2.31)%2,x,y,7,.7)
  }
 }
 const sections: [number,number][][]=[]
 for(let j=0;j<n;j++){
  const f=j/(n-1),v=f-.5,alpha=f*TAU*n/(n+1)+.24*t,az=f*Math.PI+.13*t,poly: [number,number][]=[]
  for(let i=0;i<=88;i++){
   const theta=i/88*TAU,ct=Math.cos(theta),st=Math.sin(theta)
   const rx=Math.sign(ct)*Math.pow(Math.abs(ct),.39),ry=Math.sign(st)*Math.pow(Math.abs(st),.39)
   const a=rx*.745+v*.97,b=ry*.575-v*.85-rx*.19
   const tx=(.79+.335*ct)*Math.cos(alpha),ty=(.79+.335*ct)*Math.sin(alpha),tz=.335*st
   const bx=tx*.93+.28*ty-.21*tz,by=ty*.66-.34*tx+.75*tz
   const ux=ct*Math.cos(az),uy=st,uz=ct*Math.sin(az)
   const gx=ux*.88-.475*uy,gy=.383*ux+.71*uy+.591*uz
   const x=(1-verify)*(a*(1-move)+bx*move)+verify*gx
   const y=(1-verify)*(b*(1-move)+by*move)+verify*gy
   const angle=.10*Math.sin(t*.6)+.06,co=Math.cos(angle),si=Math.sin(angle)
   poly.push([cx+r*(x*co-y*si),cy+r*(x*si+y*co)])
  }
  sections.push(poly)
 }
 g.strokeStyle='rgba(12,12,12,.61)';g.lineWidth=clamp(w*.00067,.59,1.05)
 for(let j=0;j<sections.length;j++){
  const points=sections[j]
  g.beginPath();g.moveTo(...points[0])
  for(let i=1;i<points.length;i++)g.lineTo(...points[i])
  g.closePath();g.stroke()
  if(j%7===0){
   const phase=(t*.126+j/9)%1*88,at=Math.floor(phase),k=phase-at
   const px=points[at][0]*(1-k)+points[at+1][0]*k,py=points[at][1]*(1-k)+points[at+1][1]*k
   g.beginPath();g.arc(px,py,clamp(r*.025,1.65,3.4),0,TAU);g.fillStyle='#111';g.fill()
  }
 }
}
