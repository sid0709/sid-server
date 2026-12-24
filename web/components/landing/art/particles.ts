// Binary Sid silhouette: deterministic, density-adaptive sampling of the actual Sid mark.
// Motion is kept in CSS pixels and seconds, independently of device pixel ratio.
import masks from "./masks.json" with { type: "json" };

type Particle = { x: number; y: number; dx: number; dy: number; vx: number; vy: number; bit: number; next: number; seed: number; phase: number; shade: number };
type Debris = { x: number; y: number; a: number; phase: number; scale: number; speed: number; bit: number; next: number };
export type Field = ReturnType<typeof setField>;
export type DrawGlyph = (bit: number, x: number, y: number, size: number, opacity: number) => void;
export type PointerInput = { over: boolean; x: number; y: number; vx: number; vy: number; last: number; t?: number; pulse: { t: number; x: number; y: number } };
export const clamp=(x: number,a=0,b=1)=>Math.max(a,Math.min(b,x)),TAU=2*Math.PI
function prng(seed: number){
 let n=seed
 return ()=>{n=(Math.imul(n,1664525)+1013904223)>>>0;return n/4294967296}
}
export const round2=(x: number)=>Math.round(x*100)/100
// Outline units used both for the static SVG and for the two cached canvas sprites.
export const glyphs=[
 'M0 -5C2.58 -5 3.15 -3.06 3.15 0S2.58 5 0 5 -3.15 3.06 -3.15 0 -2.58 -5 0 -5ZM0 -3.05C-1.02 -3.05 -1.12 -1.7 -1.12 0S-1.02 3.05 0 3.05 1.12 1.7 1.12 0 1.02 -3.05 0 -3.05Z',
 'M-2.82 -3.12L-.14 -4.9H1.47V3.03H3V4.9H-2.86V3.03H-.64V-2.37L-2.82 -1.08Z'
]
function maskFor(size: number){return masks[size<260?0:size<338?1:size<433?2:3]}
export function setField(w: number,h: number){
 const rng=prng(2357),s=Math.min(w*.60,h*.778),cx=w/2,cy=h*.516
 const grid=maskFor(s), dx=s/grid[0].length,dy=s/grid.length
 const points: Particle[]=[],debris: Debris[]=[]
 for(let j=0;j<grid.length;j++){
  const line=grid[j]
  for(let i=0;i<line.length;i++){
   if(line[i]!=='1')continue
   const x=cx+(i+.5)*dx-s/2,y=cy+(j+.5)*dy-s/2
   const jitter=.038*dx
   points.push({x:x+(rng()-.5)*jitter,y:y+(rng()-.5)*jitter,dx:0,dy:0,vx:0,vy:0,
    bit:rng()>.5?1:0,next:rng()*.63,seed:rng(),phase:rng()*TAU,shade:rng()>.94?.72:1})
  }
 }
 const extent=Math.min(w*.475,s*1.54)
 for(let i=0;i<Math.min(190,w*.162);i++){
  const ang=rng()*TAU,rad=.53+Math.pow(rng(),1.65)*(extent/s-.53)
  const fx=rad*Math.cos(ang),fy=rad*Math.sin(ang)
  if(Math.abs(fy)>.538||Math.abs(fx)>.48*w/s||Math.hypot(fx,fy)<.542)continue
  const z=1-(rad-.53)/Math.max(.15,extent/s-.53)
  debris.push({x:cx+fx*s,y:cy+fy*s,a:.13+.54*rng()*z,phase:rng()*TAU,scale:.73+.7*rng(),speed:.52+.56*rng(),bit:rng()>.5?1:0,next:rng()*.87})
 }
 return {w,h,s,cx,cy,points,debris,size:dy*.87,rng}
}
// A few neighbors follow each gust. Offset its footprint and vary the response
// per digit, keeping most of the logo readable even under a stationary pointer.
function localWeight(a: number,b: number,r: number,p: Particle,t: number){
 if(Math.abs(a)>r*1.22||Math.abs(b)>r*1.22)return 0
 const u=a/r,v=b/r
 const x=u+.15*Math.sin(v*5.3+t)+.12*Math.cos(p.phase)
 const y=v+.12*Math.sin(6.1*u-t*.72)+.13*Math.sin(p.phase)
 const f=1-(x*x+1.18*y*y)/(.66+.36*p.seed)
 return f>0?f*f:0
}
export function stepField(f: Field,t: number,dt: number,input: PointerInput,scroll: number,draw: DrawGlyph){
 const {points,debris,rng,s,cx,cy,size}=f
 const radius=clamp(s*.132,31,61),k=Math.min(dt,.035)
 const hover=input.over?clamp(1-(t-(input.t??t)-.15)/.38):0
 const pulse=input.pulse,age=t-pulse.t
 const dragX=Math.tanh(input.vx/420),dragY=Math.tanh(input.vy/420)
 const scrollSpread=scroll*scroll
 for(let i=0;i<points.length;i++){
  const p=points[i]
  if(t>=p.next){p.bit^=1;p.next=t+.28+.48*rng()}
  let tx=0,ty=0
  if(hover){
   const a=p.x-input.x,b=p.y-input.y
   const weight=localWeight(a,b,radius,p,t*1.6)
   if(weight){
    const strength=radius*hover*weight*(.08+.245*p.seed*p.seed)
    const flow=p.phase+Math.sin(t*2.1+p.x*.055)+t*.81
    tx=strength*(.79*Math.cos(flow)+.51*dragX+.32*a/radius)
    ty=strength*(.79*Math.sin(flow)+.51*dragY+.32*b/radius)
   }
  }
  if(age>=0&&age<.60){
   const a=p.x-pulse.x,b=p.y-pulse.y
   const weight=localWeight(a,b,1.32*radius,p,pulse.t*2.7)
   if(weight){
    const beat=(age-.115*(.5+.5*Math.cos(p.phase*2.7+pulse.t)))/(.31+.15*p.seed)
    if(beat>0&&beat<1){
     const angle=p.phase+pulse.t*3.74+.82*Math.sin(p.y*.1+beat*2)
     const strength=radius*weight*(.12+.36*p.seed)*Math.sin(beat*Math.PI)
     tx+=strength*(Math.cos(angle)+.26*a/radius)
     ty+=strength*(Math.sin(angle)+.26*b/radius)
    }
   }
  }
  // Smoothly limit the combined mouse and tap impulse, independent of input speed.
  if(tx||ty){
   const cap=radius*.46,scale=cap/Math.sqrt(cap*cap+tx*tx+ty*ty)
   tx*=scale;ty*=scale
  }
  if(scrollSpread>0){
   const shift=scrollSpread*s*(.22+.98*p.seed)
   tx+=shift*((p.x-cx)/s*1.6+Math.cos(p.phase)*.8)
   ty+=shift*((p.y-cy)/s+.58*Math.sin(p.phase))
  }
  if(tx||ty||Math.abs(p.dx)+Math.abs(p.dy)+Math.abs(p.vx)+Math.abs(p.vy)>.023){
   const loops=Math.ceil(k*110)
   for(let l=0;l<loops;l++){
    const q=k/loops
    p.vx+=(430*(tx-p.dx)-32*p.vx)*q;p.vy+=(430*(ty-p.dy)-32*p.vy)*q
    p.dx+=p.vx*q;p.dy+=p.vy*q
   }
  }else{p.dx=p.dy=p.vx=p.vy=0}
  const amount=Math.min(1,(Math.abs(p.dx)+Math.abs(p.dy))/radius)
  draw(p.bit,p.x+p.dx,p.y+p.dy,size*(1+.075*amount),p.shade*(1-.55*scrollSpread))
 }
 for(const p of debris){
  if(t>=p.next){p.bit^=1;p.next=t+.4+rng()*.63}
  const a=t*p.speed+p.phase,dist=(p.x-cx)/s
  let x=p.x+Math.cos(a)*s*.034+dist*s*scrollSpread,y=p.y+Math.sin(a*1.17)*s*.028
  if(input.over){
   const ux=x-input.x,uy=y-input.y,d=Math.hypot(ux,uy)
   if(d<radius){const drift=hover*(1-d/radius)*radius*.14;x+=drift*Math.cos(a);y+=drift*Math.sin(a)}
  }
  draw(p.bit,x,y,size*p.scale,p.a*(.83+.17*Math.cos(a))*(1-scrollSpread))
 }
}
