const [icons,flags,logo]=assets,$=q=>document.querySelector(q),$$=q=>[...document.querySelectorAll(q)],esc=s=>String(s??'').replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('"','&quot;').replaceAll("'",'&#39;'),I=(n,w=17)=>`<svg width="${w}" height="${w}" stroke="currentColor" fill="none" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" viewBox="0 0 24 24" aria-hidden="true">${icons[n]||icons['circle-dot']}</svg>`,flag=k=>`<img class="flag" src="${flags[k]}">`
const P=()=>profiles.find(p=>p.id===picked)||profiles[0],A=()=>profiles.find(p=>p.id===active)||P(),B=(a,s,cl='',hint='')=>`<button type="button" class="${cl}" data-a="${esc(a)}" ${hint?'aria-label="'+esc(hint)+'" title="'+esc(hint)+'"':''}>${s}</button>`,ib=(a,n,h,cl='')=>B(a,I(n),cl+' icon',h),badge=(s,c='')=>`<span class="badge ${c}">${s}</span>`,T=s=>s
let toastTimer
function toast(s){$('#notice').textContent=T(s);$('#notice').className='show';clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('#notice').className='',2300)}
const brand=()=>`<div class="brand"><img src="${logo}">DigiThrone</div>`
let profiles=[],picked,active=null,port,model,search='',light=localStorage.getItem('appearance')!=='dark',busy=false,pending=new Set(),start=0,previous,points=[],sort='',asc=1,offline=false
let send=s=>chrome.webview.postMessage(s),metrics=['ping','jitter','loss'],labels=['پینگ','جیتر','افت بسته'],names={xrayvless:'VLESS',shadowsocks:'Shadowsocks',wireguard:'WireGuard',vmess:'VMess',openvpn:'OpenVPN',ikev2:'IKEv2',masque:'MASQUE','masque-client':'MASQUE IP'}
document.documentElement.dir='rtl';document.documentElement.lang='fa'
function val(p,k){return pending.has(p.id)?'…':p[k]==null?'—':p[k]+(k==='loss'?'%':' ms')}
function list(){
 let rows=profiles.filter(p=>(!groupFilter||p.group===groupFilter)&&[p.name,p.group,p.type].join(' ').toLowerCase().includes(search.toLowerCase()))
 if(sort)rows.sort((a,b)=>a[sort]==null?(b[sort]==null?0:1):b[sort]==null?-1:asc*(a[sort]-b[sort]))
 return rows.map(p=>`<div class="server ${picked===p.id?'chosen':''}">${B('pick:'+p.id,(p.type==='wireguard'?flag('wg'):I('server'))+'<bdi>'+esc(p.name)+'</bdi>'+(p.id===active?'<em></em>':''),'name')}<small>${esc(p.group)}</small><bdi>${esc(names[p.type]||p.type)}</bdi>${metrics.map(k=>'<bdi class="'+(k==='loss'&&p[k]>0?'warn':'')+'">'+val(p,k)+'</bdi>').join('')}${ib('test:'+p.id,'refresh','آزمون ICMP')}</div>`).join('')||'<p>پروفایلی پیدا نشد</p>'
}
function graph(i){
 let series=points.map(v=>v[i]),max=Math.max(.01,...points.flat()),pts=series.map((y,x)=>[x*500/59,90-y/max*80])
 return '<polyline points="'+pts.join(' ')+'" fill="none" stroke="'+(i?'var(--blue)':'var(--a)')+'" stroke-width="2" vector-effect="non-scaling-stroke"/>'
}
function plot(){
 if(!$('#speed'))return
 let last=points.at(-1)
 $('#speed').innerHTML=['دانلود','آپلود'].map((l,i)=>'<div><small>'+l+'</small><bdi>'+(last?last[i].toFixed(2)+' Mbps':'—')+'</bdi></div>').join('')
 $('#plot').innerHTML=last?'<svg width="100%" height="100%" viewBox="0 0 500 100" preserveAspectRatio="none">'+graph(0)+graph(1)+'</svg>':'<small>ترافیک پس از اتصال نمایش داده می‌شود</small>'
}
let statsPending=false,unhealthy=false
function render(){
 document.body.className='Pulse'+(light?' light':'')
 if(!model||offline){$('#app').innerHTML='<p style="margin:auto">'+(offline?'ارتباط با بخش محلی قطع شد. برنامه را دوباره باز کنید.':'در حال خواندن پروفایل‌ها…')+'</p>';return}
 if(!profiles.length){$('#app').innerHTML='<div style="margin:auto">'+B('new','افزودن پروفایل','primary')+B('vpnList','VPN ویندوز')+B('feeds','اشتراک‌ها')+B('settings','تنظیمات')+'</div>';return}
 let p=P(),swap=active!=null&&picked!==active
 $('#app').innerHTML=`<header>${brand()}<i class="sep"></i><strong>Pulse</strong><div class="grow"></div><small>${ras.phase?esc(phases[ras.phase]):model.blocked?'شبکه در حال استفاده':'هستهٔ DigiThrone'}</small>${ib('viewSplit','cable',lostPaths.length?'مسیر قطع شده':'مسیر اینترنت برنامه‌ها',lostPaths.length?'warn':'')}${ib('vpnList','shield-check','VPN ویندوز · PPTP / L2TP')}${ib('feeds','cloud-download','اشتراک‌ها')}${ib('log','terminal','گزارش اتصال')}${ib('theme',light?'moon':'sun','ظاهر')}${ib('settings','settings','تنظیمات')}</header>
 <article><div class="pulseTop"><section class="quick panel"><div class="live"><em class="${active==null||unhealthy?'off':''}"></em><b>${ras.phase?esc(phases[ras.phase]):active==null?'قطع':unhealthy?'اتصال تأیید نشد':swap?'متصل به '+esc(A().name):attached?'محلی · WireGuard ویندوز':isolated?'محلی · فقط WireGuard':mode==='local'||mode==='native'?'پروکسی محلی':mode==='tun'?'TUN فعال':'پروکسی سیستم'}</b><div class="grow"></div><bdi id="timer"></bdi></div>
 <div class="chosenName"><bdi>${esc(p.name)}</bdi><small>${esc(names[p.type]||p.type)}</small>${p.type==='wireguard'?ib('wgtest:'+p.id,'activity','آزمون مسیر WireGuard'):''}${p.check?badge(esc(p.check)):''}</div>
 <div class="quality">${metrics.map((k,i)=>'<div><small>'+labels[i]+'</small><bdi>'+val(p,k)+'</bdi></div>').join('')}</div>
 <div class="chips">${['local','system','tun'].map((m,i)=>B('mode:'+m,['محلی','پروکسی سیستم','TUN'][i],m===mode?'on':model.blocked&&i?'locked':'')).join('')}</div>
 <div class="controls">${B('connect',I('power')+' '+(busy?'در حال بررسی…':swap?'تغییر سرور':active==null?'اتصال':'قطع اتصال'),'primary connect')}${swap?B('stop','قطع','soft'):''}</div></section>
 <section class="panel plot"><div class="title"><h2>ترافیک Pulse</h2><div class="grow"></div><bdi>${port?'127.0.0.1:'+port:'—'}</bdi></div><div id="speed"></div><div id="plot"></div></section></div>
 <section class="panel list"><div class="title"><h2>پروفایل‌ها</h2>${badge(profiles.length)}${ib('new','plus','افزودن پروفایل')}${ib('inspect:'+p.id,'sliders-horizontal','ویرایش پروفایل انتخاب‌شده')}<select id="groups" aria-label="گروه"><option value="">همهٔ گروه‌ها</option>${[...new Set(profiles.map(p=>p.group))].map(g=>'<option '+(g===groupFilter?'selected':'')+'>'+esc(g)+'</option>').join('')}</select><div class="grow"></div>${B('test',I('gauge')+' تست همه','soft')}</div>
 <div class="search">${I('search')}<input id="query" placeholder="جستجوی پروفایل" value="${esc(search)}"></div>
 <div class="tableWrap"><div class="server heads"><span>نام</span><span>گروه</span><span>پروتکل</span>${labels.map((l,i)=>B('sort:'+i,l+(metrics[i]===sort?(asc===1?' ↑':' ↓'):''))).join('')}<span></span></div><div id="rows">${list()}</div></div></section></article>
 <footer>${attached?'تونل ویندوز فعال می‌ماند · فقط پروکسی محلی Pulse قطع می‌شود':isolated?(probeWindows?'آزمون با DNS ویندوز':'آزمون با DoH خارج از تونل'):p.type==='wireguard'?('DNS · '+esc(dnsName(p.id))):'۱۰ درخواست ICMP به میزبان هر پروفایل · جیتر میانگین اختلاف پینگ‌های متوالی است'}<div class="grow"></div><span id="status"></span></footer>`
 plot();tick()
}
function tick(){if($('#timer'))$('#timer').textContent=active==null?'':new Date(Date.now()-start).toISOString().slice(11,19)}
const captions={test_concurrent:'تست هم‌زمان',url_test_timeout_ms:'مهلت اتصال (ms)',vpn_mtu:'MTU تونل',dns_cache_capacity:'ظرفیت کش DNS',vpn_strict_route:'مسیریابی سخت‌گیرانه',vpn_ipv6:'IPv6 تونل',enable_dns_routing:'مسیریابی DNS',dns_disable_cache:'غیرفعال‌سازی کش DNS',dns_reverse_mapping:'نگاشت معکوس',dns_optimistic:'کش خوش‌بینانه',remote_dns_disable_ipv6:'غیرفعال کردن IPv6 در DNS راه‌دور',direct_dns_disable_ipv6:'غیرفعال کردن IPv6 در DNS مستقیم',enable_tun_routing:'قواعد مسیریابی تونل',vpn_auto_redirect:'هدایت خودکار',split_tunnel_dns:'تفکیک DNS',traffic_graph_smooth:'نمودار هموار',enable_stats:'ثبت آمار',dns_use_hosts:'فایل hosts',disable_private_range_bypass:'غیرفعال کردن استثنای شبکه‌های خصوصی',disable_traffic_aggregation:'توقف تجمیع ترافیک',xray_mux_default_on:'Xray Mux',mux_default_on:'Multiplex',ui_animations:'حرکت رابط'}
const dnsLabels={tunnel:'DoH داخل تونل',doh:'DoH از مسیر ویندوز',windows:'DNS ویندوز'}
function dnsName(id){
 const v=model.wgResolvers?.[id]||'tunnel'
 return dnsLabels[v]||v+' · داخل تونل'
}
function wireguardSettings(){
 const rows=profiles.filter(p=>p.type==='wireguard').map(p=>{
  const value=model.wgResolvers?.[p.id]||'tunnel'
  const choices={...dnsLabels}
  if(!choices[value])choices[value]=dnsName(p.id)
  choices.custom='وارد کردن IP داخل تونل…'
  return '<label class="pref"><bdi>'+esc(p.name)+'</bdi><select data-wg="'+p.id+'" '+(busy||active!=null||pending.size?'disabled':'')+'>'+options(choices,value)+'</select></label>'
 })
 return rows.length?rows.join('')+'<p>برای هر پروفایل، مسیر DNS را جدا انتخاب کنید. دو گزینهٔ ویندوز ممکن است نام سایت‌ها را بیرون تونل بفرستند. تغییر پس از قطع اتصال و پایان آزمون‌ها ممکن است.</p>':'هنوز پروفایل WireGuard ندارید.'
}
let attached=false,probeWindows=false,isolated=false,requested=null,events=[],mode='local',section=0,groupFilter=''
function setting(k,label){
 let v=model.settings[k],range=model.limits[k],opts=model.choices?.[k]
 if(opts)return '<label class="pref">'+esc(k)+'<select data-pref="'+esc(k)+'">'+options(Object.fromEntries([...new Set([v,...opts])].map(x=>[x,x])),v)+'</select></label>'
 return `<label class="pref"><span>${esc(label||captions[k]||k)}<small dir="ltr">${esc(k)}</small></span>${range?'<input type="number" min="'+range[0]+'" max="'+range[1]+'" value="'+esc(v)+'" data-pref="'+k+'">':'<input type="checkbox" data-pref="'+k+'" '+(v==='true'?'checked':'')+'>'}</label>`
}
function show(){
 let items=[...new Set([...Object.keys(captions),...model.switches,...Object.keys(model.limits),...Object.keys(model.choices||{})])].filter(k=>k in model.settings)
 let groups=[items.filter(k=>/test|timeout|stats|traffic|animations/.test(k)),items.filter(k=>k.includes('dns')),items.filter(k=>!/dns|test|timeout|stats|traffic|animations/.test(k))]
 let body=section===5?events.map(x=>'<p>'+esc(x)+'</p>').join('')||'هنوز اتصالی ثبت نشده':section===6?model.routeInfo.map(x=>'<div class="pref"><span>مسیر '+esc(x.name||x.id)+' · '+(x.raw?'Raw':'Rules')+' · '+x.rules+' قانون</span>'+(x.raw?B('rules:'+x.id,'قواعد Pulse'):'')+(model.settings.current_route_id==x.id?'فعال':B('route:'+x.id,'انتخاب'))+'</div>').join(''):section===3?wireguardSettings():section===4?'<input id="findSet" placeholder="جستجوی کلید"><div dir="ltr">'+model.keys.map(k=>items.includes(k)?setting(k):'<div class="pref">'+esc(k)+'<small>'+esc(model.settings[k]??'•••')+'</small></div>').join('')+'</div>':groups[section].map(k=>setting(k)).join('')
 if(section===0)body='<div class="tools-grid">'+B('viewSplit','تفکیک و دو اینترنت','soft')+B('vpnList','PPTP · L2TP','soft')+B('listener','پورت محلی','soft')+B('viewExpert','پیشرفته','soft')+B('recovery','پشتیبان و بازیابی','soft')+B('resetask','بازنشانی تنظیمات','soft')+'</div>'+body
 if(section===1)body=B('resolver','تنظیم DNS مستقیم و HTTPS','soft')+body
 $('#overlay').innerHTML=`<div class="veil"><div class="dialog"><div class="title"><h2>تنظیمات DigiThrone</h2><div class="grow"></div>${ib('close','x','بستن')}</div><div class="scroll"><div class="chips">${['عمومی','DNS','هسته','WireGuard','همه','گزارش','مسیرها'].map((t,i)=>B('tab:'+i,t,i===section?'on':'')).join('')}</div><p>${model.count} تنظیم · ${model.groups} گروه · ${model.routes} مسیر · تنظیمات هسته در اتصال بعدی اعمال می‌شوند.</p>${section===4?(model.modified||[]).map(id=>B('restore:'+id,'بازگردانی پروفایل اصلی '+id)).join(''):''}${body}</div></div></div>`
}
document.onchange=e=>{
 let t=e.target,k=t.dataset.pref
 if(t.id==='groups'){groupFilter=t.value;render();return}
 if(t.dataset.wg&&t.value==='custom'){
  panel('DNS داخل تونل','<p>آدرس IPv4 سرور DNS این پروفایل را وارد کنید. درخواست‌ها از تونل WireGuard ارسال می‌شوند.</p><input id="wgIp" dir="ltr" required placeholder="10.0.0.1">'+B('savewg:'+t.dataset.wg,'ذخیره','primary'))
  return
 }
 if(t.dataset.wg)return change({op:'wgResolver',id:Number(t.dataset.wg),value:t.value})
 if(!k)return
 if(!t.checkValidity()){t.reportValidity();return}
 send('save:'+k+':'+(t.type==='checkbox'?t.checked:t.value))
}
document.oninput=e=>{if(e.target.id==='findSet')document.querySelectorAll('.pref').forEach(el=>el.hidden=!el.textContent.toLowerCase().includes(e.target.value.toLowerCase()));if(e.target.id==='query'){search=e.target.value;$('#rows').innerHTML=list()}}
document.onkeydown=e=>{if(e.key==='Escape'){vpnPage=false;$('#overlay').innerHTML=''}}
document.onclick=e=>{
 let a=e.target.closest('[data-a]')?.dataset.a;if(!a)return
 let [op,n]=a.split(':'),id=Number(n)
 if(op==='recovery'){
  panel('پشتیبان و بازیابی','<p>نسخهٔ پشتیبان رمزگذاری‌شده شامل پروفایل‌ها، اشتراک‌ها، قوانین و تنظیمات DigiThrone است. بازیابی به همین حساب ویندوز نیاز دارد. اطلاعات ورود VPN ویندوز جداگانه نگهداری می‌شود.</p>'+B('checkpoint',model.hasRestore?'جایگزینی پشتیبان قبلی':'ایجاد پشتیبان','primary')+(model.hasRestore?B('recoverAsk','بازیابی آخرین پشتیبان','soft'):''))
  return
 }
 if(op==='checkpoint'){change({op});return}
 if(op==='recoverAsk'){panel('بازگردانی اطلاعات','<p>آخرین پشتیبان جایگزین وضعیت فعلی می‌شود. یک کپی از وضعیت فعلی هم نگه می‌داریم.</p>'+B('recoverNow','تأیید بازیابی','primary'));return}
 if(op==='recoverNow'){change({op:'restorePoint',confirmed:true});return}
 if(vpnAction(op,id))return
 if(ras.phase&&['connect','wgtest','mode','localwg','checkwg','reuse'].includes(op))return vpnSend('vpnList')
 if(networkAction(op))return
 if(editorAction(op,id))return
 if(op==='close'){vpnPage=false;return $('#overlay').innerHTML=''}
 if(op==='tab'){section=id;return show()}
 if(op==='savewg')return change({op:'wgResolver',id,value:$('#wgIp').value.trim()})
 if(op==='reuse'&&!busy&&active==null){
  $('#overlay').innerHTML='';picked=id;mode='local';busy=true;send('start:'+id+':reuse');render();return
 }
 if(op==='wgtest'){
  if(active!=null||busy)return toast('ابتدا اتصال Pulse را قطع کنید')
  panel('آزمون مسیر WireGuard','<p>در این آزمون، دیجی‌کالا، آپارات، گوگل و مایکروسافت از تونل انتخابی، بدون قواعد مستقیم و فیلتر تبلیغات بررسی می‌شوند. پیش‌فرض این آزمون DoH از مسیر ویندوز است. اتصال محلی حتی با دسترسی محدود فعال می‌شود و قواعد Direct را کنار می‌گذارد.</p><label class="pref"><span>فقط این بار از DNS ویندوز استفاده کن</span><input type="checkbox" id="sysDns"></label><div class="chips">'+B('checkwg:'+id,'فقط آزمون','soft')+B('localwg:'+id,'آزمون و اتصال محلی','primary')+'</div>')
  return
 }
 if(op==='checkwg'||op==='localwg'){
  if(busy||active!==null||pending.size)return toast('ابتدا صبر کنید تا آزمون‌ها تمام شوند')
  probeWindows=$('#sysDns').checked;$('#overlay').innerHTML='';mode='local';change({op:'wgProbe',id,systemDns:probeWindows,connect:op==='localwg'});busy=true;render();return
 }
 if(op==='mode'){requested=null;
  if(active!=null||busy)return toast('ابتدا اتصال Pulse را قطع کنید')
  if(n!=='local'){requested=n;send('check');return}
  mode=n
 }
 if(op==='settings'){section=0;return show()}
 if(op==='log'){section=5;return show()}
 if(op==='theme'){light=!light;localStorage.setItem('appearance',light?'light':'dark')}
 if(op==='pick'&&!busy){
  picked=id
  // All profile types use the same native controller.
 }
 if(op==='sort'){asc=sort===metrics[id]?-asc:1;sort=metrics[id]}
 if(op==='test'){for(let p of profiles)if(!n||p.id===id)pending.add(p.id);send(a)}
 if(op==='connect'&&active!=null&&picked!==active)return toast('برای تغییر سرور ابتدا اتصال Pulse را قطع کنید');if((op==='connect'||op==='stop')&&!busy){busy=true;send(op==='stop'||active===picked?'stop':'start:'+picked+':'+mode)}
 render()
}
chrome.webview.addEventListener('message',e=>{
 let m=e.data
 if(typeof m==='string'){
  if($('#edit.routes')&&/^(runningApps|pickExe):/.test(m))routePanel.pick(m.split(':')[0],m.slice(m.indexOf(':')+1).split('\n').filter(Boolean))
  return
 }
 if(m.pathControlLost){busy=false;statsPending=false;render();return toast('تغییر مسیر تأیید نشد. جابه‌جایی خودکار متوقف شد. مسیرها را بررسی کنید')}
 if(m.pathDnsConflict){busy=false;render();return toast('DNS اختصاصی برنامه با تنظیم سفارشی DNS یا Fake DNS سازگار نیست')}
 if(m.switchIncomplete){busy=false;statsPending=false;render();return toast('توقف هسته تأیید نشد. جابه‌جایی خودکار متوقف شد')}
 if(m.switching){busy=true;unhealthy=true;render();return toast('در حال تغییر مسیر و اتصال مجدد TUN')}
 if(m.rates||'active' in m||m.fault==='stats'||m.unhealthy)statsPending=false
 if('unhealthy' in m||m.fault==='stats'){
  let changed=unhealthy
  unhealthy=m.unhealthy!==false
  if(changed!==unhealthy){render();toast(unhealthy?'وضعیت هسته، پورت یا حالت اتصال تأیید نشد':'اتصال هسته دوباره تأیید شد')}
  if(!m.fault)return
 }
 if(m.pathInventory){if($('#edit.routes'))routePanel.update(m);return}
 if(m.pathConflict){busy=false;render();return toast('پیش از اتصال، فهرست تفکیک و قوانین فعال کارت‌ها را بررسی کنید. برای هر برنامه فقط یک مسیر انتخاب کنید')}
 if(m.missingPath||m.pathLocked||m.pathUnsupported){
  busy=false;render()
  return toast(m.pathLocked?'قواعد Raw قفل شده‌اند. یک مسیر قابل ویرایش انتخاب کنید':m.pathUnsupported?'برای این پروفایل مسیر VPN را روی خودکار بگذارید':'کارت در دسترس نیست · '+m.missingPath)
 }
 if(m.lostPaths){
  lostPaths=m.lostPaths
  let text=lostPaths.length?'کارت قطع شد. مسیرها را بررسی کنید · '+lostPaths.join('، '):'کارت دوباره شناسایی شد. اتصال برنامه را بررسی کنید'
  events.unshift(text);render();toast(text);return
 }
 if('active' in m){
  unhealthy=false
  livePaths=m.paths||[];lostPaths=[]
  if(m.switchFailed)toast('اتصال مجدد انجام نشد. کارت‌ها و وضعیت TUN را بررسی کنید')
  if(m.rebound){
   const note='مسیر برنامه‌ها بدون راه‌اندازی مجدد TUN تغییر کرد'
   events.unshift(note);toast(note)
  }
  if(!m.rebound&&livePaths.some(p=>p.fallback))toast('مسیر پشتیبان انتخاب شد · جزئیات در بخش مسیرها')
 }
 if(m.vpn)return vpnReceive(m.vpn)
 if(m.fault==='importNative'){busy=false;render();return toast('ورود پروفایل انجام نشد. یک فایل مستقل با اطلاعات کامل انتخاب کنید')}
 if(m.fault==='vpn'){vpnTick=false;return toast('درخواست VPN انجام نشد. وضعیت ویندوز را بررسی کنید')}
 if(m.probeFailed){busy=false;render();return toast('هسته نتوانست آزمون WireGuard را شروع کند. پورت، DNS و تونل فعال ویندوز را بررسی کنید')}
 if(m.protectionRequired){busy=false;render();return toast('کلید قطع اضطراری فعال است. اتصال امن را با TUN شروع کنید')}
 if(m.migrationConflict){offline=true;$('#app').innerHTML='<p style="margin:auto">داده‌های دو نسخه متفاوت یا آسیب‌دیده است. برای جلوگیری از بازنویسی، انتقال متوقف شد. هر دو نسخه حفظ شده‌اند.</p>';return}
 if('blocked' in m){model.blocked=m.blocked;if(m.blocked){mode='local';toast('برای جلوگیری از تداخل، ابتدا DigiThrone، تونل WireGuard و پروکسی فعال ویندوز را بررسی کنید')}else if(requested&&active==null&&!busy)mode=requested;requested=null}
 if(m.fault==='feed'){busy=false;render();toast('به‌روزرسانی انجام نشد. لینک، قالب اشتراک یا ویرایش محلی را بررسی کنید.');return}
 if(m.splitView)return splitView(m.splitView)
 if(m.expertView)return expertView(m.expertView)
 if(m.fault==='port'||m.fault==='fixed'){busy=false;render();return toast(m.fault==='port'?'پورت انتخابی در حال استفاده است':'ابتدا اتصال روی پورت ثابت را قطع کنید')}
 if(m.editor)return editForm(m.editor)
 if(m.wgBusy){
  busy=false;model.blocked=true;render()
  const reuse=m.reusable&&active==null
  panel('WireGuard ویندوز فعال است',reuse?'<p>نام و IP محلی این تونل با پروفایل انتخابی یکسان است. Pulse از همین کارت شبکه و DNS ویندوز برای پروکسی محلی استفاده می‌کند. قوانین مسیریابی Pulse در این حالت اعمال نمی‌شوند.</p>'+B('reuse:'+m.id,'استفاده از تونل فعال','primary'):'<p>برای اتصال مستقل، ابتدا تونل فعال را در برنامهٔ WireGuard قطع کنید. تنظیمات ویندوز تغییر نکرد.</p>')
  return
 }
 if(m.detached)toast('تونل ویندوز قطع شد و پروکسی محلی بسته شد')
 if(m.wgReport){
  busy=false
  let results=Object.entries(m.wgReport),ok=results.filter(([,v])=>Number.isInteger(v)&&v>=200&&v<400).length
  let title=ok===0?'بدون پاسخ موفق':ok===4?'هر چهار مقصد در دسترس':'دسترسی محدود · '+ok+' از ۴'
  let r=profiles.find(p=>p.id===m.id)
  if(r)r.check=title
  events.unshift(new Date().toLocaleTimeString()+' · '+title)
  render()
  panel(title,results.map(([host,v])=>'<div class="pref"><bdi>'+esc(host)+'</bdi><bdi>'+esc(v)+'</bdi></div>').join('')+'<p>'+(m.connected?'پروکسی محلی روی 127.0.0.1:'+port+' فعال است. این حالت از قواعد مستقیم استفاده نمی‌کند.':'آزمون پایان یافت. پروکسی سیستم و TUN تغییر نکردند.')+'</p>')
  return
 }
 if(m.waitForIdle){busy=false;vpnTick=false;render()} if(m.waitForIdle)return toast('آزمون یا اتصال Pulse هنوز فعال است')
 if(m.fault==='workspace')busy=false; if(m.fault==='workspace')render(); if(m.fault==='workspace')return toast('عملیات انجام نشد. نوع پروفایل و مقادیر ورودی را بررسی کنید')
 if(m.snapshot){if(m.action==='importNative')busy=false;model=m.snapshot;if('changed' in m){$('#overlay').innerHTML='';search=groupFilter='';toast(m.action==='checkpoint'?'پشتیبان ذخیره شد':m.action==='restorePoint'?'بازیابی انجام شد':'تغییر در DigiThrone ذخیره شد')}
 if(model.skipped)toast('پروفایل اصلی تغییر کرده است. تغییرات ناسازگار اعمال نشد')
 let feedChange=m.action?.endsWith('feed')
 if(m.action==='restorePoint'){picked=null;profiles=[];events=[];points=[]}
 if(feedChange){busy=false;showFeeds()}
 let prev=new Map(profiles.filter(p=>!feedChange||p.gid!==m.changed).map(p=>[p.id,p]))
 let changed=feedChange||['rule','unrule','route'].includes(m.action)?null:m.changed
 profiles=model.profiles
 picked=profiles.find(p=>p.id===changed)?.id??profiles.find(p=>p.id===picked)?.id??profiles.find(p=>p.id===+model.settings.remember_id)?.id??profiles[0]?.id
 for(let p of profiles){
  let old=prev.get(p.id)
  if(old&&p.id!==changed){for(let k of metrics)p[k]=old[k]}
  else if(profiles.length<=32){pending.add(p.id);send('test:'+p.id)}
 }}
 if(m.conflict){$('#overlay').innerHTML='';model.blocked=true;if(active==null)mode='local';busy=false;toast('برای جلوگیری از تداخل، حالت سیستم اجرا نشد')}
 if(m.saved){model.settings[m.saved]=m.value;render();toast('در Pulse ذخیره شد');return}
 if(m.rates){points.push(m.rates);points=points.slice(-60);plot();return}
 if(m.result){let r=m.result;pending.delete(r.id);let p=profiles.find(p=>p.id===r.id);if(!p)return;Object.assign(p,r);if(r.error)p.check='خطای '+r.error;else if(p.check?.startsWith('خطای '))delete p.check
 if(!sort&&p.id!==picked){let el=document.querySelector('[data-a="pick:'+p.id+'"]')?.parentElement;if(el)el.querySelectorAll(':scope > bdi').forEach((b,i)=>{if(i){b.textContent=val(p,metrics[i-1]);b.classList.toggle('warn',i===3&&p.loss>0)}});return}}
 if('active' in m){busy=false;active=m.active;attached=!!m.attached;isolated=!!m.isolated;port=m.port;if(active!=null&&!isolated){A().check='HTTPS تأیید شد';events.unshift(new Date().toLocaleTimeString()+' · '+A().name+' · '+mode+' · HTTPS ✓')};start=Date.now();previous=null;points=[]}
 if(m.totals){let now=performance.now();if(previous){points.push(m.totals.map((v,i)=>Math.max(0,v-previous.v[i])*8/1000/Math.max(1,now-previous.t)));points=points.slice(-60)}previous={v:m.totals,t:now};plot();return}
 if('failure' in m){let row=profiles.find(p=>p.id===m.failure)
 if(row){row.check=m.dnsError?(m.handshake?'پاسخ WireGuard · خطای DNS':'خطای DNS'):m.handshake?'پاسخ WireGuard · بدون HTTPS':'HTTPS ناموفق';events.unshift(new Date().toLocaleTimeString()+' · '+row.name+' · '+row.check)}}
 if('failure' in m||m.fault){if(m.fault==='stats'){previous=null;points=[];return plot()}if(m.fault==='save'){show();return toast('ذخیره نشد')}busy=false;toast(profiles.find(r=>r.id===m.failure)?.type==='wireguard'?'HTTPS تأیید نشد. آزمون مسیر کنار نام پروفایل و تنظیمات DNS را بررسی کنید':'اتصال تأیید نشد')}
 if(m.offline&&offline)return
 if(m.offline)offline=true
 let focus=$('#query')===document.activeElement,pos=$('#query')?.selectionStart,scroll=$('.tableWrap')?.scrollTop;render();if(scroll)$('.tableWrap').scrollTop=scroll;if(focus){$('#query').focus();$('#query').setSelectionRange(pos,pos)}
})
setInterval(()=>{tick();if(active!=null&&!busy&&!offline&&!statsPending){statsPending=true;send('stats')}},1000)
render();send('init')
