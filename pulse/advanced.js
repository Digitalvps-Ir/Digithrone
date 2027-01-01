let pathDraft=[],expertDraft,routePanel,livePaths=[],lostPaths=[]
function pathStatus(){
 panel('مسیرهای این اتصال','<p>قواعد تنظیم‌شده برای TUN · وضعیت کارت‌ها هر چهار ثانیه بررسی می‌شود.</p>'+
 livePaths.map(r=>'<div class="pathLive"><bdi dir="ltr">'+esc(r.app)+'</bdi><bdi>'+esc(r.name)+'</bdi><small>'+(lostPaths.includes(r.name)?'در دسترس نیست':r.fallback?'پشتیبان':'اصلی')+'</small></div>').join('')+
 '<p>برای ویرایش یا تغییر مسیر، ابتدا اتصال DigiThrone را قطع کنید.</p>')
}
function splitView(s){
 pathDraft=s.rules.map(r=>({enabled:true,...r}))
 let nics=s.adapters||s.interfaces.map(name=>({id:name,name})),results=[],processes=[]
 panel('مسیر اینترنت برنامه‌ها','<div id="edit" class="network routes">'+
 '<div class="pathBar"><b>کارت‌های شبکه</b><div class="grow"></div>'+ib('refreshPaths','rotate-ccw','به‌روزرسانی کارت‌ها')+B('testPaths',I('activity')+' تست HTTPS','soft','درخواست مستقیم از هر کارت به Google')+'</div><div id="nics"></div>'+
 '<div class="pathCols"><label>مسیر خود VPN<select id="uplink"></select></label><label>هستهٔ TUN<select id="tunEngine">'+options({'sing-box':'sing-box',zeltun:'ZelTun'},s.engine)+'</select></label></div>'+
 '<small>مسیر VPN برای WireGuard هم اعمال می‌شود. در Include، برنامهٔ انتخابی پیش از قواعد مقصد به تونل می‌رود.</small>'+
 '<div class="pathBar"><b>خروج مستقیم برنامه‌ها</b><div class="grow"></div>'+B('running',I('monitor')+' در حال اجرا','soft')+B('files',I('folder-open')+' فایل EXE','soft')+ib('appendpath','plus','ورود دستی','soft')+'</div>'+
 '<div id="processBox" hidden><input id="filterExe" dir="ltr" placeholder="Search .exe" aria-label="جستجوی برنامه"><div id="processList"></div></div>'+
 '<small>این برنامه‌ها مستقیماً از کارت انتخابی به اینترنت وصل می‌شوند.</small>'+
 '<div class="pathHeads"><span></span><span>برنامه</span><span>کارت اصلی</span><span>پشتیبان</span></div><div id="paths"></div><label class="failover"><input type="checkbox" id="autoFailover" '+(s.autoFailover?'checked':'')+'>جابه‌جایی خودکار و بازگشت به کارت اصلی</label>'+
 '<small class="failHelp">پس از سه بررسی، اتصال‌های جدید به پشتیبان می‌روند. با Kill Switch غیرفعال است.</small>'+
 '<label class="failover"><input type="checkbox" id="showPathDns" '+(pathDraft.some(r=>r.dns)?'checked':'')+'>نمایش DNS اختصاصی هر برنامه</label>'+
 '<small id="pathDnsHelp">اختیاری · آدرس IPv4 سرویس DNS با UDP روی پورت ۵۳ که از هر دو کارت در دسترس باشد. فقط درخواست‌های شناسایی‌شدهٔ همان برنامه را مستقیم می‌فرستد. درخواست مرورگر با DoH و سرویس مشترک ویندوز جداست. برای حذف، فیلد را خالی کنید.</small>'+
 '<details id="advancedSplit" '+(s.mode!=='off'?'open':'')+'><summary>تفکیک سایر برنامه‌ها</summary>'+
 '<label>حالت تفکیک<select id="splitMode">'+options({off:'قواعد عادی پروفایل',include:'فقط برنامه‌های فهرست از پروکسی',exclude:'برنامه‌های فهرست مستقیم'},s.mode)+'</select></label>'+
 '<small>در حالت «فقط برنامه‌های فهرست»، برنامه‌های دیگر حتی روی پورت محلی می‌توانند مستقیم وصل شوند. آزمون داخلی DigiThrone جداگانه از پروکسی عبور می‌کند.</small><label>هر نام یا مسیر EXE در یک سطر<textarea id="splitApps" dir="ltr" placeholder="app.exe">'+esc(s.apps)+'</textarea></label></details>'+
 '<small>تفکیک فقط در TUN با sing-box فعال است. آزمون HTTPS مستقیماً به Google می‌رود.</small>'+
 '<div class="pathBar pathSave"><small id="pathHint" role="status"></small><div class="grow"></div>'+B('savesplit','ذخیره برای اتصال بعدی','primary')+'</div></div>')
 const el=$('#edit.routes')
 let choose=(obj,key,empty)=>{
  let name=obj[key]||'',uid=obj[key+'Id']
  const match=nics.find(n=>uid?n.id===uid:n.name===name)
  if(match){obj[key]=name=match.name;obj[key+'Id']=match.id}
  let selected=match?match.id:name?'missing':''
  return options(Object.fromEntries([['',empty],...(selected==='missing'?[['missing',name+' · ناموجود']]:[]),...nics.map(n=>[n.id,n.name])]),selected)
 }
 function set(obj,key,val){
  if(val==='missing')return
  obj[key]=nics.find(n=>n.id===val)?.name||''
  obj[key+'Id']=val
 }
 function paintNics(){
  $('#nics').innerHTML=nics.map(n=>{
   return '<div class="nic">'+I(n.kind==='wifi'||(!n.kind&&/wi-?fi/i.test(n.name))?'wifi':'ethernet-port',19)+'<bdi>'+esc(n.name)+'</bdi>'+(n.routes||[n]).map(r=>{
    const result=results.find(x=>x.id===n.id&&x.ip===r.ip)
    return '<span dir="ltr">IPv'+(r.family||4)+(result?' · '+(result.error==='accessDenied'?'ویندوز دسترسی مستقیم را رد کرد (10013)':result.ms==null?'بدون پاسخ':result.ms+' ms'):'')+(r.ip?' · '+esc(r.ip)+' → '+esc(r.gateway):'')+'</span>'
   }).join('')+'</div>'
  }).join('')||'<p>کارت فعال دارای آدرس و دروازه پیدا نشد.</p>'
  $('#uplink').innerHTML=choose(s,'vpn','خودکار · ویندوز')
  $('#uplink').onchange=e=>set(s,'vpn',e.target.value)
 }
 function paint(){
  $('#paths').innerHTML=pathDraft.map((r,i)=>'<div class="netrow"><input type="checkbox" aria-label="فعال" '+(r.enabled?'checked':'')+'><input aria-label="برنامه" placeholder="game.exe" value="'+esc(r.app)+'" title="'+esc(r.app)+'" dir="ltr"><select aria-label="کارت اصلی" title="کارت اصلی">'+choose(r,'interface','انتخاب کارت')+'</select><select aria-label="پشتیبان" title="پشتیبان">'+choose(r,'backup','بدون پشتیبان')+'</select>'+ib('droppath:'+i,'x','حذف')+'<input class="pathDns" aria-label="DNS اختصاصی" dir="ltr" placeholder="DNS · IPv4" value="'+esc(r.dns||'')+'"></div>').join('')||'<div class="pathEmpty">برای افزودن یک یا چند برنامه، فایل یا نام آن‌ها را انتخاب کنید.</div>'
  $$('#paths .netrow').forEach((row,i)=>{
   const r=pathDraft[i],inputs=row.querySelectorAll('input'),selects=row.querySelectorAll('select')
   inputs[0].onchange=e=>r.enabled=e.target.checked
   inputs[1].oninput=e=>r.app=e.target.value
   inputs[2].oninput=e=>r.dns=e.target.value.trim()
   selects[0].onchange=e=>set(r,'interface',e.target.value)
   selects[1].onchange=e=>set(r,'backup',e.target.value)
   row.querySelector('button').onclick=e=>{e.stopPropagation();pathDraft.splice(i,1);paint()}
  })
  $('#pathHint').textContent=pathDraft.length+' برنامه'
 }
 function add(items){
  for(const app of items){
   if(pathDraft.length>=128){toast('حداکثر ۱۲۸ برنامه');break}
   if(app&&pathDraft.some(r=>r.app.toLowerCase()===app.toLowerCase())){toast('برنامه در فهرست وجود دارد');continue}
   pathDraft.push({app,interface:'',enabled:true})
  }
  paint()
 }
 function list(){
  let f=$('#filterExe').value.toLowerCase(),box=$('#processList')
  box.replaceChildren()
  for(let name of processes.filter(a=>a.toLowerCase().includes(f))){
   let b=document.createElement('button');b.textContent=name;b.dir='ltr';b.type='button'
   b.onclick=()=>{add([name]);b.disabled=true}
   box.append(b)
  }
 }
 function on(action,fn){el.querySelector('[data-a="'+action+'"]').onclick=e=>{e.stopPropagation();fn(e.currentTarget)}}
 on('appendpath',()=>{add(['']);$('#paths .netrow:last-child input[dir]')?.focus()})
 on('files',()=>send('pickExe'))
 on('running',()=>{if($('#processBox').hidden)send('runningApps');else $('#processBox').hidden=true})
 on('refreshPaths',()=>change({op:'pathInventory'}))
 on('testPaths',b=>{if(change({op:'pathInventory',test:true})){b.disabled=true;b.textContent='در حال آزمون…'}})
 $('#filterExe').oninput=list
 routePanel={
  pick:(type,items)=>{
   if(type==='pickExe')add(items)
   else{processes=items;$('#processBox').hidden=false;list();$('#filterExe').focus()}
  },
  update:m=>{
   nics=m.pathInventory;results=m.checks||[]
   let b=el.querySelector('[data-a="testPaths"]');b.disabled=false;b.innerHTML=I('activity')+' تست HTTPS'
   paintNics();paint()
  },
  save:()=>{
   let mode=$('#splitMode').value,apps=$('#splitApps').value,engine=$('#tunEngine').value
   let seen=[],selected=mode==='off'?[]:apps.toLowerCase().split(/\r?\n/).map(a=>a.trim().replaceAll('/','\\')).filter(Boolean)
   let error=t=>{$('#pathHint').textContent=t;toast(t)}
   if(mode!=='off'&&!selected.length)return error('فهرست تفکیک خالی است')
   if(engine!=='sing-box'&&(s.vpn||pathDraft.some(r=>r.enabled)))return error('مسیر اختصاصی به sing-box نیاز دارد')
   for(const r of pathDraft){
    let a=r.app.trim().toLowerCase().replaceAll('/','\\')
    if(!a.endsWith('.exe')||!r.interface)return error('نام EXE و کارت اصلی را مشخص کنید')
    if(r.dns&&(!/^(?:\d{1,3}\.){3}\d{1,3}$/.test(r.dns)||r.dns.split('.').some(n=>String(+n)!==n||+n>255)||/^(?:127\.|169\.254\.|0\.0\.0\.0$|255\.255\.255\.255$)/.test(r.dns)||(+r.dns.split('.')[0]>=224&&+r.dns.split('.')[0]<240)))return error('آدرس IPv4 معتبر برای DNS وارد کنید')
    if(r.backup===r.interface)return error('کارت اصلی و پشتیبان باید متفاوت باشند')
    const overlaps=b=>a===b||a.endsWith('\\'+b)||b.endsWith('\\'+a)
    if(seen.some(overlaps))return error('برای این برنامه قبلاً کارت شبکه تعیین شده است')
    if(r.enabled&&selected.some(overlaps))return error('این برنامه در فهرست تفکیک هم هست. قانون کارت شبکه را غیرفعال کنید یا برنامه را از فهرست بردارید')
    seen.push(a)
   }
   change({op:'split',engine,autoFailover:$('#autoFailover').checked,vpn:s.vpn,vpnId:s.vpnId,mode,apps,rules:pathDraft})
  }
 }
 paintNics();paint()
}
function expertView(s){
 expertDraft=s.values
 const names={ntp_outbound:'مسیر همگام‌سازی زمان',core_box_underlying_dns:'DNS پایه · آدرس IP یا local',dns_predefined_rules:'نگاشت DNS · در هر سطر IP و نام‌های دامنه',domain_strategy:'ترتیب انتخاب IP در DNS',outbound_domain_strategy:'انتخاب IP خروجی',dns_query_timeout:'مهلت DNS',dns_optimistic_timeout:'مهلت کش خوش‌بینانه',vpn_tun_ipv4_cidr:'آدرس IPv4 تونل',vpn_tun_ipv6_cidr:'آدرس IPv6 تونل',vpn_private_ranges:'محدوده‌های خصوصی، هر سطر یک CIDR',ntp_interval:'دورهٔ همگام‌سازی',ntp_server_address:'سرور زمان',mux_mode:'حالت Mux',xray_mux_xudp_proxy_udp443:'UDP 443 در XUDP',fragment_size:'اندازهٔ قطعات',fragment_sleep:'فاصلهٔ ارسال قطعات'}
 const families=(s.families||[]).map(v=>'IPv'+v).join(' + ')
 let html='<label>انتخاب IP برای DNS<select id="familyPolicy">'+options({auto:'خودکار با توجه به مسیرهای شبکه',ipv4:'فقط IPv4 در DNS هسته',manual:'طبق تنظیمات دستی پروفایل'},s.family||'auto')+'</select></label>'+
  '<small>مسیرهای کارت‌ها · <bdi dir="ltr">'+esc(families||'—')+'</bdi></small>'+
  '<p>در حالت خودکار، اگر فقط IPv4 در دسترس باشد، DNS مستقیم پاسخ IPv6 نمی‌دهد. انتخاب دستی IP و تنظیمات DNS سفارشی حفظ می‌شوند. این گزینه نشانی‌های ثابت یا DNS داخلی مرورگر را تغییر نمی‌دهد.</p>'
 for(let [label,pattern] of [['DNS و زمان',/dns_|_dns$|strategy|ntp_/],['شبکهٔ خصوصی و TUN',/^vpn_/],['QUIC و HTTP/2',/^h2_|quic_/],['Mux و انتقال',/mux_|fragment_/]]){
  html+='<details><summary>'+label+'</summary>'
  for(let [k,v] of Object.entries(s.values)){
   if(!pattern.test(k))continue
   const range=s.numbers[k],items=s.choices[k],id=' data-advanced="'+esc(k)+'" dir="ltr"'
   let input=items?'<select'+id+'>'+options(Object.fromEntries([...new Set([v,...items])].map(a=>[a,a||'پیش‌فرض'])),v)+'</select>':['vpn_private_ranges','dns_predefined_rules'].includes(k)?'<textarea'+id+'>'+esc(v)+'</textarea>':'<input'+id+' value="'+esc(v)+'" '+(range?'type="number" min="'+range[0]+'" max="'+range[1]+'"':/timeout|period|interval/.test(k)?'placeholder="5s"':'')+'>'
   html+='<label>'+esc(names[k]||k.replaceAll('_',' '))+input+'</label>'
  }
  html+='</details>'
 }
 panel('تنظیمات پیشرفته','<div id="edit" class="network"><p>تغییرات هسته در اتصال بعدی محلی، پروکسی سیستم یا TUN اعمال می‌شوند.</p>'+html+B('saveexpert','ذخیرهٔ تغییرات','primary')+'</div>')
}
function networkAction(op){
 if(op==='viewSplit'&&active!=null&&livePaths.length){pathStatus();return true}
 if(op==='viewSplit'||op==='viewExpert'){change({op});return true}
 if(op==='savesplit'){
  routePanel.save()
  return true
 }
 if(op==='saveexpert'){
  let values={}
  for(let el of $$('[data-advanced]')){
   if(!el.checkValidity()){el.reportValidity();return true}
   if(el.value!==expertDraft[el.dataset.advanced])values[el.dataset.advanced]=el.value
  }
  change({op:'expert',values,family:$('#familyPolicy').value});return true
 }
 if(op==='listener'){
  panel('پورت محلی','<div id="edit"><label>SOCKS و HTTP روی 127.0.0.1<input id="mixedPort" type="number" min="0" max="65535" value="'+(model.listener||0)+'"></label><p>صفر برای انتخاب خودکار. پورت ثابت باید بین ۱۰۲۴ و ۶۵۵۳۵ باشد و توسط برنامهٔ دیگری استفاده نشود.</p>'+B('savelistener','ذخیره','primary')+'</div>')
  return true
 }
 if(op==='savelistener'){change({op:'listener',port:$('#mixedPort').value});return true}
 if(op==='resetask'){panel('بازگردانی','<p>تنظیمات پیشرفته، پورت و تفکیک برنامه‌ها به مقادیر اولیه برگردند؟</p>'+B('resetexpert','بازگردانی','primary'));return true}
 if(op==='resetexpert'){change({op});return true}
 return false
}
