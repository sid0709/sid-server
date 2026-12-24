import test from "node:test";
import assert from "node:assert/strict";
import { setField, stepField } from "../components/landing/art/particles.ts";

const noDraw = () => {};
function measure(w, h, kind) {
  const f = setField(w, h);
  const x = f.cx - f.s*.25, y = f.cy - .031*f.s;
  const input = {x,y,vx:0,vy:0,last:0,over:kind==="hover",t:0,pulse:{x,y,t:kind==="tap"?0:-20}};
  const prev = f.points.map(p => p.bit), peak = f.points.map(() => 0);
  let changes=0, spread=0, drift=0, inward=0, outward=0;
  for (let frame=0; frame<=360; frame++) {
    stepField(f, frame/60, 1/60, input, 0, noDraw);
    if (frame===30) input.over=false;
    f.points.forEach((p,j) => {
      if (p.bit!==prev[j]) { prev[j]=p.bit; changes++; }
      const d=Math.hypot(p.dx,p.dy);
      peak[j]=Math.max(peak[j],d);
      if(d>1) {
        spread=Math.max(spread,Math.hypot(p.x-x,p.y-y));
        const dot=p.dx*(p.x-x)+p.dy*(p.y-y);
        if(dot>0)outward++;else inward++;
      }
      if(frame>=120)drift=Math.max(drift,d);
    });
  }
  return {speed:changes/f.points.length/6, peak:Math.max(...peak), spread, drift, affected:peak.filter(v=>v>1).length/f.points.length, inward, outward};
}
for (const [w,h] of [[1440,468],[1280,374],[390,354],[320,278]]) {
  for (const mode of ["hover","tap"]) test(`binary field ${w}×${h}, ${mode}`, () => {
    const stats=measure(w,h,mode);
    assert(stats.speed>1.6&&stats.speed<2.1, `flips/sec: ${stats.speed}`);
    assert(stats.peak>1&&stats.peak<20, `peak displacement: ${stats.peak}`);
    assert(stats.spread<85, `affected radius: ${stats.spread}`);
    assert(stats.affected<.15, `fraction affected: ${stats.affected}`);
    assert(stats.drift<.06, `residual displacement: ${stats.drift}`);
    assert(stats.inward>0&&stats.outward>0, "non-radial motion must include both directions");
  });
}
test("density and starting positions are deterministic", () => {
  const a=setField(1440,468),b=setField(1440,468);
  assert.deepEqual(a.points,b.points);
  assert.deepEqual(a.debris,b.debris);
  assert(a.points.length>1000);
  assert(setField(390,354).points.length<a.points.length);
});
test("scroll scattering regroups and glyphs stay binary", () => {
  const f=setField(1440,468), input={x:0,y:0,vx:0,vy:0,last:0,over:false,pulse:{x:0,y:0,t:-10}};
  let seen=0;
  for(let i=0;i<180;i++) stepField(f,i/60,1/60,input,i<60?.8:0,(bit,x,y,size,opacity)=>{
    assert(bit===0||bit===1);
    assert(Number.isFinite(x)&&Number.isFinite(y)&&size>0&&opacity>=0&&opacity<=1);
    seen++;
  });
  assert(seen>0);
  assert(f.points.every(p=>Math.hypot(p.dx,p.dy)<.06));
});
