function change(q){
 if(busy||active!=null||pending.size)return toast('ابتدا آزمون‌ها و اتصال DigiThrone را تمام کنید')
 let bytes=new TextEncoder().encode(JSON.stringify(q))
 if(bytes.length>95000)return toast('حجم ورودی بیش از حد مجاز است')
 let data=''
 for(let b of bytes)data+=String.fromCharCode(b)
 send('workspace:'+btoa(data));return true
}
function panel(title,html){
 const back=$('.preferences,.backPrefs')?ib('tab:'+section,'arrow-right','بازگشت به تنظیمات','backPrefs'):''
 $('#overlay').innerHTML='<div class="veil detailVeil"><div class="dialog detailPane" role="dialog" aria-modal="true" aria-label="'+esc(title)+'"><div class="title">'+back+'<h2>'+esc(title)+'</h2><div class="grow"></div>'+ib('close','x','بستن')+'</div><div class="scroll">'+html+'</div></div></div>'
}
function options(obj,val){
 return Object.entries(obj).map(([k,v])=>'<option value="'+esc(k)+'" '+(k===String(val)?'selected':'')+'>'+esc(v)+'</option>').join('')
}
function editForm(data={}){
 let p=profiles.find(r=>r.id===data.id)
 let kinds={wireguard:'WireGuard',shadowsocks:'Shadowsocks',vmess:'VMess · TCP',xrayvless:'VLESS · TCP + TLS'}
 let field=(key,label,value='',type='text')=>'<label>'+label+'<input autocomplete="off" type="'+type+'" name="'+key+'" value="'+esc(value)+'" maxlength="256" dir="auto"></label>'
 const wgFields='<div id="wg"><label>فایل WireGuard<input type="file" id="conf" accept=".conf"></label><textarea name="config" spellcheck="false" autocomplete="off" maxlength="65536" dir="ltr" aria-label="WireGuard" placeholder="[Interface] … [Peer]">'+esc(data.config||'')+'</textarea>'+
 (p?'<small>برای نگه داشتن کلیدهای ذخیره‌شده، عبارت &lt;keep&gt; را تغییر ندهید.</small>':'')+
 field('gateway','آدرس محلی اختیاری روتر · IP:Port',data.gateway)+
 '<small>فقط برای یک همتا و روی شبکهٔ فعلی ثبت کنید. با تطبیق دروازه از آدرس محلی استفاده می‌شود. بیرون از این شبکه آدرس اصلی حفظ می‌شود.</small>'+
 '<label>DNS در حالت Include<select name="includeDns">'+options({default:'طبق تنظیمات تفکیک برنامه‌ها',shared:'قواعد DNS پروفایل برای همهٔ برنامه‌ها'},data.includeDns||'default')+'</select></label>'+
 field('probe','مقصد آزمون داخل تونل · IP:Port',data.probe)+
 '<small>برای شبکهٔ خصوصی، مقصد TCP مجاز وارد کنید. پیش‌فرض مسیر کامل 1.1.1.1 یا 9.9.9.9 روی پورت 443 است. اولین DNS فایل فعال می‌شود. بقیه در پروفایل می‌مانند.</small></div>'
 panel(p?'ویرایش پروفایل':'پروفایل جدید','<form id="edit" autocomplete="off" data-id="'+(p?.id??'')+'">'+
 field('name','نام',p?.name)+'<label>گروه<select name="group">'+options(model.groupNames,p?.gid)+'</select></label>'+
 (p?'':'<label>پروتکل<select id="kind" name="kind">'+options(kinds,'wireguard')+'</select></label>')+
 '<div id="endpoint">'+field('host','میزبان',data.host)+field('port','پورت',data.port,'number')+'</div>'+
 (p?(p.type==='wireguard'?wgFields:'<p>کلیدها و سایر مشخصات پروفایل حفظ می‌شوند.</p>'):wgFields+'<div id="auth">'+field('secret','رمز یا UUID','','password')+'<label id="method">رمزنگاری<select name="method"><option>aes-256-gcm</option><option>aes-128-gcm</option><option>chacha20-ietf-poly1305</option></select></label><div id="sni">'+field('sni','SNI (اختیاری)')+'</div></div>')+
 '<div class="chips">'+B('commit',p?'ذخیره':'افزودن','primary')+(p?B('copy','ذخیرهٔ کپی')+B('remove','حذف از DigiThrone'):'')+'</div></form>')
 let f=$('#edit')
 f.onsubmit=e=>{e.preventDefault();f.querySelector('[data-a="commit"]').click()}
 if(p?.type==='wireguard')$('#endpoint').hidden=true
 if(!p){
  f.insertAdjacentHTML('beforeend','<div class="chips">'+B('vpnList','PPTP / L2TP','soft')+B('importPage','OpenVPN / IKEv2 / MASQUE','soft')+'</div>')
  let update=()=>{let kind=$('#kind').value,wg=kind==='wireguard';$('#wg').hidden=!wg;$('#endpoint').hidden=$('#auth').hidden=wg;$('#method').hidden=kind!=='shadowsocks';$('#sni').hidden=kind!=='xrayvless'}
  $('#kind').onchange=update;update()
 }
 if($('#conf')){
  $('#conf').onchange=async e=>{let file=e.target.files[0];if(!file)return;if(file.size>65536){f.elements.config.value='';return toast('فایل بزرگ است')};f.elements.config.value=await file.text();f.elements.gateway.value='';f.elements.includeDns.value='default';if(!f.elements.name.value)f.elements.name.value=file.name.replace(/\.conf$/i,'')}
 }
 f.elements.name.focus()
}
function editorAction(op,id){
 if(op==='importPage'){
  panel('ورود با هستهٔ داخلی','<div id="edit"><label>گروه<select id="impGroup">'+options(model.groupNames,1)+'</select></label><label>یک فایل مستقل .ovpn یا JSON سازگار با sing-box<input type="file" id="impFile" accept=".ovpn,.json,.txt"></label><textarea dir="ltr" placeholder="masque://…" id="impText" maxlength="65536"></textarea><p>یک پروفایل را از منبع مورد اعتماد انتخاب کنید. این پروفایل‌ها از حالت محلی کامل، پروکسی سیستم یا TUN استفاده می‌کنند.</p>'+B('importNative','بررسی و افزودن','primary')+'</div>')
  $('#impFile').onchange=async e=>{const f=e.target.files[0],box=$('#impText');if(f&&f.size<=65536)box.value=await f.text();else {box.value='';toast('حداکثر اندازه ۶۴ کیلوبایت است')}}
  return true
 }
 if(op==='importNative'){
  const text=$('#impText').value.trim()
  if(!text||busy||active!=null||pending.size||ras.phase){toast('محتوای فایل و وضعیت اتصال یا آزمون را بررسی کنید');return true}
  if(new TextEncoder().encode(text).length>65536){toast('فایل بیش از حد بزرگ است');return true}
  if(!change({op,group:Number($('#impGroup').value),text}))return true;busy=true;$('#overlay').innerHTML='';render()
  return true
 }
 if(op==='inspect'&&['openvpn','ikev2','masque-client','masque'].includes(P()?.type)){
  panel('مدیریت پروفایل واردشده','<p>برای تغییر مشخصات، فایل اصلاح‌شده را جداگانه وارد کنید.</p>'+B('importPage','ورود پروفایل','soft')+B('removeImported:'+id,'حذف از DigiThrone','soft'))
  return true
 }
 if(op==='removeImported'){panel('حذف از DigiThrone',B('confirmRemove:'+id,'تأیید حذف','primary'));return true}
 if(op==='resolver'){
  panel('سرورهای DNS','<div id="edit"><label>DNS رمزگذاری‌شده<input id="remote" dir="ltr" autocomplete="off" maxlength="1024" placeholder="https://1.1.1.1/dns-query" value="'+esc(model.resolver?.remote_dns)+'"></label><label>DNS مستقیم<input id="direct" dir="ltr" placeholder="local" value="'+esc(model.resolver?.direct_dns)+'"></label><p>برای بازگشت به تنظیمات اولیه، هر دو کادر را خالی و ذخیره کنید. مقادیر جدید از اتصال بعدی استفاده می‌شوند.</p>'+B('saveresolver','ذخیره','primary')+'</div>')
  return true
 }
 if(op==='saveresolver'){change({op:'resolver',remote:$('#remote').value,direct:$('#direct').value});return true}
 if(op==='feeds'){showFeeds();return true}
 if(op==='askreset'){panel('بازگردانی اشتراک','<p>کپی اشتراک و پروفایل‌های دریافتی آن از DigiThrone حذف می‌شوند. داده‌های نسخهٔ اصلی تغییر نمی‌کنند.</p>'+B('resetfeed:'+id,'تأیید','primary'));return true}
 if(['addfeed','refreshfeed','resetfeed'].includes(op)){
  if(busy||active!==null||pending.size){toast('ابتدا آزمون‌ها و اتصال DigiThrone را تمام کنید');return true}
  let q={op,id}
  if(op==='addfeed'){
   q.url=$('#feedurl').value.trim();q.name=$('#feedname').value.trim()
   if(!q.name||!q.url.startsWith('https://')){toast('نام و لینک HTTPS لازم است');return true}
  }
  change(q);busy=true;toast('در حال بررسی اشتراک…');return true
 }
 if(op==='rules'){
  let items=model.customRules?.[id]||[]
  let listing=items.map((r,i)=>'<div class="pref"><bdi>'+esc(r.domain?.[0]??r.domain_suffix?.[0]??r.ip_cidr?.[0]??r.process_name?.[0]??r.process_path?.[0]??r.network?.[0]??('Port '+r.port?.[0]))+'</bdi> '+(r.outbound===-2?'مستقیم':'پروکسی')+B('unrule:'+i,'حذف')+'</div>').join('')
  panel('قواعد مسیریابی DigiThrone','<p>قواعد جدید پس از تشخیص ترافیک و پیش از قواعد اولیه بررسی می‌شوند. آخرین قاعده اولویت دارد.</p><div id="edit" data-route="'+id+'"><label>نوع<select id="field"><option value="domain_suffix">دامنه و زیردامنه‌ها</option><option value="domain">دامنهٔ دقیق</option><option value="ip_cidr">IP / CIDR</option><option value="port">پورت مقصد</option><option value="network">TCP یا UDP</option><option value="process_name">نام فایل EXE</option><option value="process_path">مسیر کامل EXE</option></select></label><label>مقصد<input id="destination" dir="ltr" maxlength="1024"></label><label>مسیر<select id="via"><option value="proxy">پروکسی</option><option value="direct">مستقیم</option></select></label>'+B('rule:'+id,'افزودن قاعده','primary')+listing+'</div>')
  return true
 }
 if(op==='rule'){change({op,id,field:$('#field').value,value:$('#destination').value,via:$('#via').value});return true}
 if(op==='unrule'){change({op,id:Number($('#edit').dataset.route),index:id});return true}
 if(op==='new'){editForm();return true}
 if(op==='inspect'||op==='restore'||op==='route'||op==='confirmRemove'){change({op:op==='confirmRemove'?'remove':op,id});return true}
 if(['copy','commit','remove'].includes(op)){
  let f=$('#edit'),i=Number(f.dataset.id)
  if(op==='remove'){panel('حذف پروفایل','<p>پروفایل اصلی بدون تغییر می‌ماند. نسخهٔ ساخته‌شده داخل DigiThrone با حذف از دست می‌رود.</p>'+B('confirmRemove:'+i,'تأیید حذف','primary'));return true}
  let q=Object.fromEntries(new FormData(f));q.id=i;q.op=op==='copy'?'copy':i?'edit':'new'
  if(!q.name.trim())return toast('نام پروفایل را وارد کنید')||true
  change(q);return true
 }
 return false
}

function showFeeds(){
 let list=(model.feeds||[]).map(f=>'<div class="pref"><span>'+esc(f.name)+'<small>'+(f.updated?new Date(f.updated*1000).toLocaleString('fa-IR'):'از نسخهٔ اصلی')+'</small></span><div>'+B('refreshfeed:'+f.id,'به‌روزرسانی')+(f.updated?B('askreset:'+f.id,f.added?'حذف':'بازگردانی'):'')+'</div></div>').join('')
 panel('اشتراک‌ها',list+'<div id="edit"><label>نام گروه<input id="feedname" autocomplete="off" maxlength="100"></label><label>لینک HTTPS<input id="feedurl" type="password" maxlength="8192" autocomplete="off" dir="ltr"></label>'+B('addfeed','دریافت و افزودن','primary')+'<p>اشتراک متنی یا Base64 شامل WireGuard، VLESS، Shadowsocks و VMess. به‌روزرسانی فقط در DigiThrone اعمال می‌شود. در صورت خطا فهرست قبلی حفظ می‌شود.</p></div>')
}
