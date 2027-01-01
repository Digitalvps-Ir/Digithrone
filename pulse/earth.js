// Local orthographic projection. Only profile metadata goes on this globe.
const Earth=(()=>{
 const [places,lines]=earthData, D=Math.PI/180, pi=Math.PI, tau=2*pi
 const locale=new Intl.DisplayNames(['fa'],{type:'region'})
 const media=matchMedia('(prefers-reduced-motion: reduce)')
 let canvas,ctx,stage,observer,raf=0,intersects=false,last=0,start=0,drag,tilt=28,yaw=16,toX=16,toY=28,prevX,prevY,profile,location,marks=[],hits=[],width,height,r,ox,oy,back,colors
 let vx=0,vy=0,layer,layerYaw,layerTilt,layerCtx
 const enabled=()=>!media.matches&&model?.settings.ui_animations!=='false'
 const delta=(a,b)=>((a-b)%360+540)%360-180
 const limit=x=>Math.min(80,Math.max(-80,x))
 const regional=/[\u{1F1E6}-\u{1F1FF}]{2}/u
 const known=k=>Object.hasOwn(places,k)?k:k==='UK'?'GB':''
 const namesByCountry=new Map()
 for(const lang of [locale,new Intl.DisplayNames(['en'],{type:'region'})]){
  for(const k of Object.keys(places))namesByCountry.set(lang.of(k).toUpperCase(),k)
 }
 function locate(p){
  if(!p)return ''
  const code=String(p.country||'').trim().toUpperCase()
  const saved=known(code)||namesByCountry.get(code)
  if(saved)return saved
  const name=String(p.name||'').trim()
  const emoji=(code+' '+name).match(regional)
  if(emoji)return known(Array.from(emoji[0],k=>String.fromCharCode(k.codePointAt(0)-127397)).join(''))
  const tag=name.match(/^\[([A-Za-z]{2})\]/)
  return tag?known(tag[1].toUpperCase()):namesByCountry.get(name.toUpperCase())||''
 }
 const picture=k=>k?'<img class="nation" alt="'+esc(locale.of(k))+'" src="'+flags[k]+'">':''
 function displayName(p,k){
  return k?String(p.name).replace(regional,'').trim()||locale.of(k):p.name
 }
 function row(p){
  const k=locate(p)
  return (picture(k)||(p.type==='wireguard'?flag('wg'):I('server')))+'<bdi>'+esc(displayName(p,k))+'</bdi>'
 }
 let marker,preview
 function markup(){
  const item=P(),code=locate(item),swap=active!=null&&active!==item.id
  const title=code?locale.of(code):'\u0646\u0627\u0645\u0634\u062e\u0635'
  return '<section class="panel plot earthPanel"><div class="earthView"><canvas id="planet" tabindex="0" role="img" aria-label="\u06a9\u0634\u0648\u0631 \u067e\u0631\u0648\u0641\u0627\u06cc\u0644\u060c '+esc(title)+'\u061b \u0686\u0631\u062e\u0634 \u0628\u0627 \u06a9\u0644\u06cc\u062f\u0647\u0627\u06cc \u062c\u0647\u062a \u0648 \u0628\u0627\u0632\u06af\u0634\u062a \u0628\u0627 Home"></canvas>'+
   (code?'<span class="earthFlag" aria-hidden="true" hidden>'+picture(code)+'</span>':'')+ib('centerMap','map-pin','\u0645\u0631\u06a9\u0632 \u0646\u0642\u0634\u0647 \u0631\u0648\u06cc \u067e\u0631\u0648\u0641\u0627\u06cc\u0644','centerMap')+'<span class="pinLabel" hidden></span></div>'+
   '<div class="flowView"><div class="geoTitle">'+I('globe-2',16)+'<span>'+(swap?'\u067e\u06cc\u0634\u200c\u0646\u0645\u0627\u06cc\u0634 \u06a9\u0634\u0648\u0631':active!=null?'\u06a9\u0634\u0648\u0631 \u067e\u0631\u0648\u0641\u0627\u06cc\u0644 \u0641\u0639\u0627\u0644':'\u06a9\u0634\u0648\u0631 \u067e\u0631\u0648\u0641\u0627\u06cc\u0644')+'</span></div>'+
   '<div class="countryName">'+picture(code)+'<b class="place" title="'+esc(title)+'">'+esc(title)+'</b></div><bdi class="mapProfile">'+esc(displayName(item,code))+'</bdi><div id="speed"></div><div id="plot"></div><bdi class="proxyPort">'+(swap?'ترافیک · '+esc(A().name):port?'127.0.0.1:'+port:'')+'</bdi></div></section>'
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
  vx=vy=0;prevX=yaw;prevY=tilt;toX=lng;toY=limit(lat+4);start=performance.now()
  if(!enabled()){yaw=toX;tilt=toY;start=0}
  wake()
 }
 function resize(){
  if(!canvas?.isConnected)return
  const dpr=Math.min(2,devicePixelRatio||1)
  if(back&&width===canvas.clientWidth&&height===canvas.clientHeight&&canvas.width===Math.round(width*dpr))return
  width=canvas.clientWidth;height=canvas.clientHeight
  if(!width||!height)return
  canvas.width=Math.round(width*dpr);canvas.height=Math.round(height*dpr)
  ctx.setTransform(dpr,0,0,dpr,0,0)
  // Keep the atmosphere inside both axes, even on short laptop windows.
  ox=width/2;oy=height/2;r=Math.min(ox,oy)/1.14
  layer=document.createElement('canvas');layer.width=canvas.width;layer.height=canvas.height
  layerCtx=layer.getContext('2d');layerCtx.scale(dpr,dpr);layerYaw=NaN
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
  const moving=enabled(),dt=last?Math.max(0,Math.min(40,t-last)):0
  if(start){
   const a=moving?Math.min(1,Math.max(0,(t-start)/680)):1,b=a*a*(3-2*a)
   yaw=prevX+delta(toX,prevX)*b;tilt=prevY+(toY-prevY)*b
   if(a===1)start=0
  }
  // Apply gentle idle drift to the actual camera so grabbing never snaps.
  if(moving&&!start&&!drag){
   const decay=Math.exp(-dt/185)
   yaw+=vx*185*(1-decay)+Math.cos(t/6000)*dt*(location ? .0008 : .002)
   tilt=limit(tilt+vy*185*(1-decay));vx*=decay;vy*=decay
  }
  const spin=yaw*D
  const sy=Math.sin(spin),cy=Math.cos(spin),sx=Math.sin(tilt*D),cx=Math.cos(tilt*D)
  let c=ctx
  function project(lon,lat){
   const v=lon*D-spin,w=lat*D,b=Math.cos(w),z=b*Math.cos(v),y=Math.sin(w)
   return [ox+r*b*Math.sin(v),oy-r*(y*cx-z*sx),z*cx+y*sx]
  }
  // Cache coastlines until their projected displacement exceeds a fraction of a pixel.
  if(!Number.isFinite(layerYaw)||Math.hypot(yaw-layerYaw,tilt-layerTilt)*D*r>.12||!moving){
   layerYaw=yaw;layerTilt=tilt;c=layerCtx
   c.clearRect(0,0,width,height);c.drawImage(back,0,0,width,height)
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
   c=ctx
  }
  c.clearRect(0,0,width,height);c.drawImage(layer,0,0,width,height)
  hits=[]
  let pin=false
  const focus=location&&project(...places[location])
  for(let code of marks){
   const [u,v,z]=project(...places[code])
   if(z<.04||v<0||v>height)continue
   // Keep nearby countries from merging into the selected marker.
   if(code!==location&&focus&&focus[2]>0&&Math.hypot(u-focus[0],v-focus[1])<11)continue
   hits.push({u,v,code})
   const primary=location===code,ink=primary?colors[6]:colors[4]
   const pulse=primary&&!preview&&active!=null&&!unhealthy&&moving?(t%2100)/2100:0
   if(primary){
    const edge=Math.min(u,width-u,v,height-v)
    const ring=Math.max(.33,Math.min(1,(edge-2)/22))
    if(marker){
     pin=true
     const below=v<44||(u<60&&v<86)
     if(marker.classList.contains('below')!==below)marker.classList.toggle('below',below)
     const x=Math.max(u<60&&v<32?59:17,Math.min(width-17,u))
     marker.style.transform='translate3d('+x+'px,'+v+'px,0)'
    }
    const levels=preview?[0,0]:points.at(-1)||[0,0]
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
     c.beginPath();c.arc(u,v,(14+j*5)*ring,a,a+.4+f*4.7)
     c.lineWidth=1.9;c.lineCap='round';c.strokeStyle=j?colors[4]:ink;c.stroke()
    }
    c.beginPath();c.arc(u,v,(10+pulse*12)*ring,0,tau);c.fillStyle=ink+'30';c.fill()
   }
   c.beginPath();c.arc(u,v,primary?5:3,0,tau);c.fillStyle=ink;c.fill();c.strokeStyle='#fff';c.lineWidth=1.6;c.stroke()
  }
  if(marker&&marker.hidden===pin)marker.hidden=!pin
 }
 const visible=()=>canvas?.isConnected&&!document.hidden&&intersects&&!$('#overlay').childElementCount
 function tick(t){
  raf=0
  if(!visible()){last=0;return}
  draw(t);last=t
  if(enabled())raf=requestAnimationFrame(tick)
 }
 function wake(){
  if(!visible())return
  if(!enabled()){cancelAnimationFrame(raf);raf=0;last=vx=vy=0;draw(performance.now());return}
  if(!raf){last=0;raf=requestAnimationFrame(tick)}
 }
 function unmount(){
  cancelAnimationFrame(raf);raf=0;drag=null
  observer?.disconnect();stage?.disconnect();layer=layerCtx=marker=null;last=0;canvas=null;back=null;ctx=null
 }
 function sync(){
  hits=[];marker=$('.earthFlag');preview=active!=null&&active!==P().id
  location=locate(P());marks=[...new Set(profiles.map(locate).filter(Boolean))].filter(c=>c!==location)
  if(location)marks.push(location)
  const focus=P().id+'|'+location
  if(profile!==focus){profile=focus;recenter()}
  else wake()
 }
 function select(){
  const tmp=document.createElement('template');tmp.innerHTML=markup()
  const next=q=>tmp.content.querySelector(q)
  canvas.setAttribute('aria-label',next('#planet').getAttribute('aria-label'))
  $('.pinLabel').hidden=true
  $('.earthFlag')?.remove()
  if(next('.earthFlag'))canvas.after(next('.earthFlag'))
  for(const q of ['.geoTitle','.countryName','.mapProfile','.proxyPort'])$(q).replaceWith(next(q))
  sync()
 }
 function mount(){
  const el=$('#planet');if(!el)return
  hits=[];canvas=el;ctx=el.getContext('2d');if(!ctx)return
  sync()
  const label=$('.pinLabel')
  el.onpointerdown=e=>{
   if(e.button!==0||e.isPrimary===false||drag)return
   drag={id:e.pointerId,x:e.clientX,y:e.clientY,lon:yaw,lat:tilt,t:e.timeStamp,started:false}
   vx=vy=start=0;label.hidden=true;el.setPointerCapture(e.pointerId)
  }
  el.onpointermove=e=>{
   if(drag){
    if(e.pointerId!==drag.id)return
    const dx=e.clientX-drag.x,dy=e.clientY-drag.y
    if(!drag.started){
     if(Math.hypot(dx,dy)<(e.pointerType==='touch'?6:2))return
     // Let the scroll container own a vertical gesture from the very first sample.
     if(e.pointerType==='touch'&&Math.abs(dy)>=Math.abs(dx)){
      drag=null
      if(el.hasPointerCapture(e.pointerId))el.releasePointerCapture(e.pointerId)
      wake();return
     }
    }
    const gain=50/Math.max(70,r),dt=Math.max(5,e.timeStamp-drag.t)
    const x=drag.lon-dx*gain,y=limit(drag.lat+dy*gain)
    const speed=d=>Math.max(-.24,Math.min(.24,d/dt))
    vx=.55*vx+.45*speed(x-yaw);vy=.55*vy+.45*speed(y-tilt)
    yaw=x;tilt=y;drag.t=e.timeStamp;drag.started=true;wake()
    return
   }
   const h=[...hits].reverse().find(p=>Math.hypot(p.u-e.offsetX,p.v-e.offsetY)<11)
   label.hidden=!h||h.code===location
   if(!label.hidden){label.innerHTML=picture(h.code)+esc(locale.of(h.code));const edge=label.offsetWidth/2+3;label.style.left=Math.min(width-edge,Math.max(edge,h.u))+'px';label.style.top=Math.max(6,h.v-40)+'px'}
  }
  el.onpointerleave=()=>label.hidden=true
  el.onpointerup=el.onpointercancel=el.onlostpointercapture=e=>{
   if(!drag||drag.id!==e.pointerId)return
   if(e.type==='pointercancel'){yaw=drag.lon;tilt=drag.lat}
   if(e.type!=='pointerup'||e.timeStamp-drag.t>75||!drag.started)vx=vy=0
   drag=null;wake()
  }
  el.onkeydown=e=>{
   const k=e.key
   if(k==='Home'){e.preventDefault();recenter();return}
   if(!k.startsWith('Arrow'))return
   e.preventDefault();vx=vy=start=0;yaw+=k==='ArrowLeft'?-12:k==='ArrowRight'?12:0
   tilt=limit(tilt+(k==='ArrowUp'?10:k==='ArrowDown'?-10:0));wake()
  }
  observer=new ResizeObserver(resize);observer.observe(el)
  stage=new IntersectionObserver(entries=>{intersects=entries[0].isIntersecting;wake()});stage.observe(el)
  intersects=true;resize()
 }
 document.addEventListener('visibilitychange',wake)
 media.addEventListener('change',wake)
 new MutationObserver(()=>{if(!$('#overlay').childElementCount)wake()}).observe($('#overlay'),{childList:true})
 return {row,select,mount,unmount,markup,recenter,wake}
})()
