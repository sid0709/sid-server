import { clamp, round2, setField, stepField, type Field, type PointerInput } from "./particles";
import { locations, wire, wireTransform, renderEngine } from "./geometry";
import { surface, type Surface } from "./surface";

const states = [["Your tabs","Page map"],["Model","Browser"],["Result","Evidence"]];

export function mountMotion(root: HTMLElement) {
  const $ = <T extends Element = HTMLElement>(s: string) => root.querySelector<T>(s)!;
  const all = <T extends Element = HTMLElement>(s: string) => [...root.querySelectorAll<T>(s)];
  const field = $("#field"), plane = $<SVGSVGElement>("#planes"), tour = $("#harness"), pin = $(".pin");
  const topCanvas = $<HTMLCanvasElement>("#binary"), engine = $<HTMLCanvasElement>("#engine");
  const stack = $<SVGSVGElement>("#stack"), endOrbit = $<SVGSVGElement>("#finishOrbit");
  const pause = $<HTMLButtonElement>("#motion"), scatter = $<HTMLButtonElement>("#scatter");
  const stage = $("#stage"), stepButtons = all<HTMLButtonElement>("#steps button"), lesson = all<HTMLParagraphElement>("#lesson p");
  const navHeight = () => document.querySelector("header.nav")?.getBoundingClientRect().height ?? 65;
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  const listeners = new AbortController();
  const signal = listeners.signal;
  const input: PointerInput = {over:false,x:0,y:0,vx:0,vy:0,last:0,pulse:{t:-10,x:0,y:0}};
  const aim = {x:0,y:0,tx:0,ty:0};
  let running = !reduce.matches, clock = 0, stamp = 0, raf = 0, scrollFrame = 0;
  let index = 0, sectionProgress = 0, scatterProgress = 0, stackOffset = 0, footerOffset = 0;
  let particles: Field | undefined, objects: ReturnType<typeof locations> = [];
  let target: Surface | null = null, source: Surface | null = null, groups: Element[] = [];

  const eventPoint = (e: PointerEvent) => {
    const rect = field.getBoundingClientRect();
    return {x:e.clientX - rect.left,y:e.clientY - rect.top};
  };
  function point(e: PointerEvent) {
    if (!running || !particles) return;
    const {x,y} = eventPoint(e), elapsed = Math.max(12, e.timeStamp - input.last);
    input.vx = input.over ? clamp((x-input.x)*1000/elapsed,-1100,1100) : 0;
    input.vy = input.over ? clamp((y-input.y)*1000/elapsed,-1100,1100) : 0;
    Object.assign(input,{x,y,t:clock,last:e.timeStamp,over:true});
    aim.tx=x/particles.w-.5; aim.ty=y/particles.h-.5;
  }
  function release() { input.over=false; aim.tx=aim.ty=0; input.vx=input.vy=0; }
  function burst(x: number,y: number) { if (running) input.pulse={x,y,t:clock}; }
  field.addEventListener("pointermove",point,{passive:true,signal});
  field.addEventListener("pointerdown",e=>{point(e);const p=eventPoint(e);burst(p.x,p.y);},{passive:true,signal});
  field.addEventListener("pointerleave",release,{signal});
  field.addEventListener("pointercancel",release,{signal});
  field.addEventListener("pointerup",e=>{if(e.pointerType!=="mouse")release();},{signal});
  scatter.addEventListener("click",()=>{if(particles) burst(particles.cx,particles.cy);},{signal});
  if (matchMedia("(pointer:coarse)").matches) scatter.querySelector("span")!.textContent="Tap the logo to scatter the digits";

  function renderHero(dt: number) {
    if (!source || !particles) return;
    const {w,h,g,number}=source;
    g.clearRect(0,0,w,h);
    input.vx*=Math.exp(-dt*14);input.vy*=Math.exp(-dt*14);
    aim.x+=(aim.tx-aim.x)*clamp(dt*6);aim.y+=(aim.ty-aim.y)*clamp(dt*6);
    const out=running?scatterProgress:0;
    stepField(particles,clock,dt,input,out,number);
    g.globalAlpha=1;
    groups.forEach((group,i)=>group.setAttribute("transform",wireTransform(objects[i],i,clock,out,aim.x,aim.y)));
  }
  function renderHarness() {
    if(!target)return;
    const {w,h,g,number}=target;
    g.globalAlpha=1;g.clearRect(0,0,w,h);
    renderEngine(g,w,h,running?sectionProgress:index*.5,clock,(...params)=>{number(...params);g.globalAlpha=1;});
  }
  function resize() {
    // Do not reseed the field when only the harness or a different section resizes.
    const bounds = topCanvas.getBoundingClientRect();
    if (!source || source.w !== bounds.width || source.h !== bounds.height) {
      source=surface(topCanvas);
      if(source){
        particles=setField(source.w,source.h);
        for(const p of particles.points)p.next+=clock;
        for(const p of particles.debris)p.next+=clock;
        objects=locations(source.w,source.h);
        plane.setAttribute("viewBox","0 0 "+source.w+" "+source.h);
        // Only numerical geometry produced by wire(), not content or external SVG.
        plane.innerHTML=objects.map((p,i)=>'<g stroke-width="'+(i>1?1.15:.59)+'">'+wire(p[0],p[5])+'</g>').join("");
        groups=[...plane.children];
        renderHero(0);
        field.classList.add("ready");
      }
    }
    const engineBounds=engine.getBoundingClientRect();
    if (!target||target.w!==engineBounds.width||target.h!==engineBounds.height) target=surface(engine);
    if(target) renderHarness();
  }
  stack.innerHTML="<g>"+wire(3,15)+"</g>";
  const active = new Set<Element>();
  function draw(dt: number) {
    if(active.has(field)) renderHero(dt);
    if(active.has(engine)) renderHarness();
    if(active.has(stack)) stack.firstElementChild?.setAttribute("transform","translate(0 "+round2(6*Math.sin(clock)+stackOffset*14)+") rotate("+round2(16+12*Math.sin(clock*.5)+stackOffset*145)+")");
    if(active.has(endOrbit)) endOrbit.firstElementChild?.setAttribute("transform","rotate("+round2(7*Math.sin(clock*.55)+footerOffset*8)+")");
  }
  function tick(now: number) {
    raf=0;
    if(!running||document.hidden||active.size===0)return;
    const dt=Math.min(.045,(now-stamp)/1000);
    if(dt>=.013){ clock+=dt;stamp=now;draw(dt); }
    raf=requestAnimationFrame(tick);
  }
  function start() {
    if(!raf&&running&&active.size&&!document.hidden){stamp=performance.now();raf=requestAnimationFrame(tick);}
  }
  function state(i: number) {
    index=i;
    stepButtons.forEach((b,j)=>b.setAttribute("aria-pressed",String(j===i)));
    lesson.forEach((p,j)=>p.hidden=j!==i);
    $("#from").textContent=states[i][0];$("#to").textContent=states[i][1];
    if(!running) renderHarness();
  }
  function travel() { return Math.max(0,tour.offsetHeight-pin.offsetHeight); }
  stepButtons.forEach((button,i)=>button.addEventListener("click",()=>{
    const distance=travel();
    if(distance>0&&getComputedStyle(pin).position==="sticky"){
      window.scrollTo({top:window.scrollY+tour.getBoundingClientRect().top-navHeight()+distance*[.07,.50,.93][i],behavior:"instant"});
    }
    state(i);sectionProgress=i*.5;renderHarness();
  },{signal}));
  function scrollEffects() {
    scrollFrame=0;
    const center=field.getBoundingClientRect();
    const y=clamp((navHeight()-center.top)/Math.max(center.height,1));
    scatterProgress=running?clamp((y-.045)*1.38):0;
    const range=travel();
    if(range>0&&getComputedStyle(pin).position==="sticky"){
      sectionProgress=clamp((navHeight()-tour.getBoundingClientRect().top)/range);
      const next=Math.min(2,Math.floor(sectionProgress*3));
      if(next!==index) state(next);
    }
    const fit=stage?.querySelector<HTMLElement>(".sw-fit");
    if(fit){
      const p=clamp((innerHeight-stage.getBoundingClientRect().top)/(innerHeight*.6));
      fit.style.transform=running&&innerWidth>760&&!stage.classList.contains("zoom")?"scale("+(.948+.052*p)+")":"";
    }
    stackOffset=clamp(stack.getBoundingClientRect().top/innerHeight)-.5;
    footerOffset=clamp(endOrbit.getBoundingClientRect().top/innerHeight)-.5;
  }
  function queue() { if(!scrollFrame)scrollFrame=requestAnimationFrame(scrollEffects); }
  function play(on: boolean) {
    running=on;
    pause.title=on?"Pause animation":"Play animation";
    pause.setAttribute("aria-label",pause.title);
    $("[data-pause]").hidden=!on;$("[data-play]").hidden=on;
    scatter.disabled=!on;
    if(!on){
      cancelAnimationFrame(raf);raf=0;release();aim.x=aim.y=0;input.pulse.t=-10;
      if(particles)for(const p of particles.points)p.vx=p.vy=p.dx=p.dy=0;
      renderHero(0);renderHarness();
    }else start();
    scrollEffects();
  }
  resize();
  const visibility=new IntersectionObserver(es=>{
    for(const e of es){if(e.isIntersecting)active.add(e.target);else active.delete(e.target);}
    if(!running)draw(0);
    start();
  });
  [field,engine,stack,endOrbit].forEach(el=>visibility.observe(el));
  const dimensions=new ResizeObserver(()=>{resize();queue();});
  dimensions.observe(field);dimensions.observe(engine);
  window.addEventListener("scroll",queue,{passive:true,signal});
  window.addEventListener("resize",queue,{signal});
  window.addEventListener("blur",release,{signal});
  document.addEventListener("visibilitychange",()=>{release();if(document.hidden){cancelAnimationFrame(raf);raf=0;}else start();},{signal});
  pause.addEventListener("click",()=>play(!running),{signal});
  reduce.addEventListener("change",()=>play(!reduce.matches),{signal});
  play(running);
  return () => {
    listeners.abort();visibility.disconnect();dimensions.disconnect();
    cancelAnimationFrame(raf);cancelAnimationFrame(scrollFrame);
    field.classList.remove("ready");
  };
}
