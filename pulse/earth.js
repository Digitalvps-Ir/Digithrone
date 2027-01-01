// Local orthographic projection. Only profile metadata goes on this globe.
const Earth=(()=>{
 const [places,lines]=earthData, D=Math.PI/180, pi=Math.PI, tau=2*pi
 const locale=new Intl.DisplayNames(['fa'],{type:'region'})
 const media=matchMedia('(prefers-reduced-motion: reduce)')
 let canvas,ctx,stage,observer,raf=0,intersects=false,last=0,start=0,drag,tilt=28,yaw=16,toX=16,toY=28,prevX,prevY,profile,location,marks=[],hits=[],width,height,r,ox,oy,back,colors
 const enabled=()=>!media.matches&&model?.settings.ui_animations!=='false'
 const delta=(a,b)=>((a-b)%360+540)%360-180
 const limit=x=>Math.min(80,Math.max(-80,x))
 function locate(p){
  if(!p)return ''
  const code=String(p.country||'').toUpperCase().trim()
  if(places[code])return code
  const flag=p.name.match(/[\u{1F1E6}-\u{1F1FF}]{2}/u)
  if(!flag)return ''
  const hint=Array.from(flag[0],k=>String.fromCharCode(k.codePointAt(0)-127397)).join('')
  return places[hint]?hint:''
 }
 function markup(){
  const item=A(),code=locate(item)
  return '<section class="panel plot earthPanel"><div class="earthView"><canvas id="planet" tabindex="0" role="img" aria-label="کرهٔ زمین، کشور پروفایل‌ها؛ چرخش با کلیدهای جهت و بازگشت با Home"></canvas>'+ib('centerMap','map-pin','مرکز نقشه روی پروفایل','centerMap')+'<span class="pinLabel" hidden></span></div><div class="flowView"><div class="geoTitle">'+I('globe-2',16)+'<span>کشور پروفایل'+(active!==null?' فعال':'')+'</span></div><b class="place">'+(code?esc(locale.of(code)):'نامشخص')+'</b><bdi class="mapProfile">'+esc(item.name)+'</bdi><div id="speed"></div><div id="plot"></div><bdi class="proxyPort">'+(port?'127.0.0.1:'+port:'')+'</bdi></div></section>'
 }
 // Convert coastline scanlines once into a small unit sphere of dot centers.
 const dots=[]
 for(const [lat,ranges] of Object.entries(lines)){
  const y=Number(lat)
  if(y%2!==0)continue
  const a=Math.sin(y*D),b=Math.cos(y*D),step=2/b
  for(const [lo,hi] of ranges)for(let x=Math.ceil(lo/10/step)*step;x<=hi/10;x+=step)dots.push(b*Math.sin(x*D),a,b*Math.cos(x*D))
 }
 function recenter(){
  const [lng,lat]=places[location]||[19,32]
  prevX=yaw;prevY=tilt;toX=lng;toY=limit(lat-8);start=performance.now()
  if(!enabled()){yaw=toX;tilt=toY;start=0}
  wake()
 }
 function resize(){
  if(!canvas?.isConnected)return
  const dpr=Math.min(2,devicePixelRatio||1)
  width=canvas.clientWidth;height=canvas.clientHeight
  if(!width||!height)return
  canvas.width=Math.round(width*dpr);canvas.height=Math.round(height*dpr)
  ctx.setTransform(dpr,0,0,dpr,0,0)
  r=Math.min(width*.457,height*.649);ox=width*.495;oy=height*.535
  colors=light?['#19456c','#427da6','#6ba8c6','#d7f5ff','#107eae','#ffffff','#e31e51']:['#020b1a','#103153','#226083','#a8e7ff','#61cbff','#ceeaff','#ff5575']
  back=document.createElement('canvas');back.width=canvas.width;back.height=canvas.height
  const c=back.getContext('2d');c.scale(dpr,dpr)
  let g=c.createRadialGradient(ox,oy,.9*r,ox,oy,r*1.14)
  g.addColorStop(0,'#38bdf854');g.addColorStop(1,'#38bdf800');c.fillStyle=g;c.fillRect(0,0,width,height)
  const grad=c.createRadialGradient(ox-.43*r,oy-.56*r,.03*r,ox-.25*r,oy-.38*r,1.38*r)
  grad.addColorStop(0,light?'#effbff':colors[2]);grad.addColorStop(.58,light?'#c9e5f1':colors[1]);grad.addColorStop(1,light?'#92c4df':colors[0])
  c.beginPath();c.arc(ox,oy,r,0,tau);c.fillStyle=grad;c.fill()
  g=c.createRadialGradient(ox,oy,.89*r,ox,oy,r)
  g.addColorStop(0,'#62cdff00');g.addColorStop(.91,'#6cc7ff42');g.addColorStop(1,'#c9f3ffde')
  c.fillStyle=g;c.fill();c.lineWidth=1;c.strokeStyle=light?'#8fc2d9':'#59b4de';c.stroke()
  wake()
 }
 function draw(t){
  if(!back||!width||!height)return
  const moving=enabled()&&!drag
  if(start){
   const a=moving?Math.min(1,Math.max(0,(t-start)/680)):1,b=1-(1-a)**4
   yaw=prevX+delta(toX,prevX)*b;tilt=prevY+(toY-prevY)*b
   if(a===1)start=0
  }
  const spin=(yaw+(moving?Math.sin(t/6900)*(location?3:10):0))*D
  const sy=Math.sin(spin),cy=Math.cos(spin),sx=Math.sin(tilt*D),cx=Math.cos(tilt*D)
  const c=ctx
  c.clearRect(0,0,width,height);c.drawImage(back,0,0,width,height)
  function project(lon,lat){
   const v=lon*D-spin,w=lat*D,b=Math.cos(w),z=b*Math.cos(v),y=Math.sin(w)
   return [ox+r*b*Math.sin(v),oy-r*(y*cx-z*sx),z*cx+y*sx]
  }
  c.beginPath()
  function grid(x,y,dx,dy,count){
   let pen=false
   for(let i=0;i<=count;i++){
    const [u,v,z]=project(x+dx*i,y+dy*i)
    if(z>0){if(pen)c.lineTo(u,v);else c.moveTo(u,v)}
    pen=z>0
   }
  }
  for(let y=-75;y<=75;y+=15)grid(-180,y,5,0,72)
  for(let x=0;x<360;x+=20)grid(x,-90,0,5,36)
  c.lineWidth=.65;c.strokeStyle=light?'#3d799829':'#9cd9ff2b';c.stroke()
  c.beginPath()
  for(let i=0;i<dots.length;i+=3){
   const X=dots[i],Y=dots[i+1],Z=dots[i+2],z=X*sy+Z*cy,depth=z*cx+Y*sx
   if(depth<=.015)continue
   const u=ox+r*(X*cy-Z*sy),v=oy-r*(Y*cx-z*sx),size=Math.max(.48,r*.0105*Math.sqrt(depth))
   c.moveTo(u+size,v);c.arc(u,v,size,0,tau)
  }
  c.fillStyle=light?'#27759ed1':'#8adaffcf';c.fill()
  hits=[]
  for(let code of marks){
   const [u,v,z]=project(...places[code])
   if(z<.04||v<0||v>height)continue
   hits.push({u,v,code})
   const primary=location===code,ink=primary?colors[6]:colors[4]
   const pulse=primary&&active!=null&&!unhealthy&&moving?(t%2100)/2100:0
   if(primary){
    const levels=points.at(-1)||[0,0]
    // Draw to the edge of the traffic readout, never invent a local address.
    if(active!=null&&!unhealthy&&width-u>45){
     const end=width-3,dx=end-u
     for(let j=0;j<2;j++)if(levels[j]>0){
      const tone=j?(light?'#5751c9':'#9b9dff'):ink
      const endY=height*(j ? .67 : .56),bend=Math.min(height*.35,dx*.45)
      const a=u+dx*.50,b=j?Math.min(height,v+bend):Math.max(0,v-bend)
      const grad=c.createLinearGradient(u,v,end,endY)
      grad.addColorStop(0,tone+'cc');grad.addColorStop(1,tone+'15')
      c.beginPath();c.moveTo(u,v);c.quadraticCurveTo(a,b,end,endY);c.strokeStyle=grad;c.lineWidth=1.25;c.stroke()
      let t0=moving?((t%2400)/2400):.55
      if(j)t0=1-t0
      const k=1-t0,px=k*k*u+2*k*t0*a+t0*t0*end,py=k*k*v+2*k*t0*b+t0*t0*endY
      c.beginPath();c.arc(px,py,2.5,0,tau);c.fillStyle=tone;c.fill()
     }
    }
    for(let j=0;j<2;j++)if(active!=null&&!unhealthy&&levels[j]>0){
     // The two arcs are rate indicators anchored to the active profile.
     const f=Math.min(1,Math.log2(1+levels[j])/8),a=(moving?t/1200:0)*(j?1:-1)
     c.beginPath();c.arc(u,v,14+j*5,a,a+.4+f*4.7)
     c.lineWidth=1.9;c.lineCap='round';c.strokeStyle=j?colors[4]:ink;c.stroke()
    }
    c.beginPath();c.arc(u,v,10+pulse*12,0,tau);c.fillStyle=ink+'30';c.fill()
   }
   c.beginPath();c.arc(u,v,primary?5:3,0,tau);c.fillStyle=ink;c.fill();c.strokeStyle='#fff';c.lineWidth=1.6;c.stroke()
  }
 }
 function tick(t){
  raf=0
  if(!canvas?.isConnected||document.hidden||!intersects||$('#overlay').childElementCount)return
  if(t-last>(drag||start?12:40)){draw(t);last=t}
  if((enabled()&&!drag)||start)raf=requestAnimationFrame(tick)
 }
 function wake(){
  if(!canvas?.isConnected||document.hidden||!intersects||$('#overlay').childElementCount)return
  if(!enabled()||drag){draw(performance.now());return}
  if(!raf){last=0;raf=requestAnimationFrame(tick)}
 }
 function unmount(){
  cancelAnimationFrame(raf);raf=0;drag=null
  observer?.disconnect();stage?.disconnect();canvas=null;back=null;ctx=null
 }
 function mount(){
  const el=$('#planet');if(!el)return
  canvas=el;ctx=el.getContext('2d');if(!ctx)return
  location=locate(A());marks=[...new Set(profiles.map(locate).filter(Boolean))].filter(c=>c!==location)
  if(location)marks.push(location)
  const focus=A().id+'|'+location
  if(profile!==focus){profile=focus;recenter()}
  const label=$('.pinLabel')
  el.onpointerdown=e=>{
   if(e.button!==0)return
   drag=[e.clientX,e.clientY,yaw,tilt];start=0;label.hidden=true;el.setPointerCapture(e.pointerId)
  }
  el.onpointermove=e=>{
   if(drag){
    yaw=drag[2]-(e.clientX-drag[0])*.45;tilt=limit(drag[3]+(e.clientY-drag[1])*.45)
    if(!raf)raf=requestAnimationFrame(t=>{raf=0;draw(t);if(!drag)wake()})
    return
   }
   const h=[...hits].reverse().find(p=>Math.hypot(p.u-e.offsetX,p.v-e.offsetY)<11)
   label.hidden=!h
   if(h){label.textContent=locale.of(h.code);label.style.left=Math.min(width-52,Math.max(52,h.u))+'px';label.style.top=Math.max(6,h.v-40)+'px'}
  }
  el.onpointerleave=()=>label.hidden=true
  el.onlostpointercapture=()=>{drag=null;wake()}
  el.onkeydown=e=>{
   const k=e.key
   if(k==='Home'){e.preventDefault();recenter();return}
   if(!k.startsWith('Arrow'))return
   e.preventDefault();start=0;yaw+=k==='ArrowLeft'?-12:k==='ArrowRight'?12:0
   tilt=limit(tilt+(k==='ArrowUp'?10:k==='ArrowDown'?-10:0));wake()
  }
  observer=new ResizeObserver(resize);observer.observe(el)
  stage=new IntersectionObserver(entries=>{intersects=entries[0].isIntersecting;wake()});stage.observe(el)
  intersects=true;resize()
 }
 document.addEventListener('visibilitychange',wake)
 media.addEventListener('change',wake)
 new MutationObserver(()=>{if(!$('#overlay').childElementCount)wake()}).observe($('#overlay'),{childList:true})
 return {mount,unmount,markup,recenter,wake}
})()
