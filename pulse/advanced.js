let pathDraft=[],expertDraft
function splitView(s){
 pathDraft=s.rules.map(r=>({...r}))
 const optionsFor=selected=>options(Object.fromEntries(['',...new Set([...s.interfaces,selected].filter(Boolean))].map(n=>[n,n?(s.interfaces.includes(n)?n:n+' · در دسترس نیست'):'خودکار'])),selected)
 panel('تفکیک برنامه‌ها و اینترنت','<div id="edit" class="network">'+
 '<label>هستهٔ TUN<select id="tunEngine">'+options({'sing-box':'sing-box',zeltun:'ZelTun'},s.engine)+'</select></label>'+
 '<label>اینترنت VPN<select id="uplink">'+optionsFor(s.vpn)+'</select></label>'+
 '<label>حالت تفکیک<select id="splitMode">'+options({off:'خاموش',include:'فقط برنامه‌های فهرست از پروکسی',exclude:'برنامه‌های فهرست مستقیم'},s.mode)+'</select></label>'+
 '<label>یک نام یا مسیر exe در هر سطر<textarea id="splitApps" dir="ltr" placeholder="app.exe">'+esc(s.apps)+'</textarea></label>'+
 '<p>اینترنت مستقیم هر برنامه · فقط sing-box</p><div id="paths"></div>'+B('appendpath','افزودن برنامه','soft')+
 '<p>هنگام فعال بودن TUN اعمال می‌شود. برای حذف محدودیت رابط، حالت خودکار را انتخاب کنید.</p>'+B('savesplit','ذخیره','primary')+'</div>')
 function paint(){
  $('#paths').innerHTML=pathDraft.map((r,i)=>'<div class="netrow"><input aria-label="برنامه" placeholder="game.exe" value="'+esc(r.app)+'" dir="ltr"><select aria-label="اینترنت">'+optionsFor(r.interface)+'</select>'+ib('droppath:'+i,'x','حذف')+'</div>').join('')
  $$('#paths .netrow').forEach((el,i)=>{
   el.querySelector('input').oninput=e=>pathDraft[i].app=e.target.value
   el.querySelector('select').onchange=e=>pathDraft[i].interface=e.target.value
   el.querySelector('button').onclick=e=>{e.stopPropagation();pathDraft.splice(i,1);paint()}
  })
 }
 paint()
 $('[data-a="appendpath"]').onclick=e=>{e.stopPropagation();pathDraft.push({app:'',interface:''});paint()}
}
function expertView(s){
 expertDraft=s.values
 const names={domain_strategy:'ترتیب انتخاب IP در DNS',outbound_domain_strategy:'انتخاب IP خروجی',dns_query_timeout:'مهلت DNS',dns_optimistic_timeout:'مهلت کش خوش‌بینانه',vpn_tun_ipv4_cidr:'آدرس IPv4 تونل',vpn_tun_ipv6_cidr:'آدرس IPv6 تونل',vpn_private_ranges:'محدوده‌های خصوصی، هر سطر یک CIDR',ntp_interval:'دورهٔ همگام‌سازی',ntp_server_address:'سرور زمان',mux_mode:'حالت Mux',xray_mux_xudp_proxy_udp443:'UDP 443 در XUDP',fragment_size:'اندازهٔ قطعات',fragment_sleep:'فاصلهٔ ارسال قطعات'}
 let html=''
 for(let [label,pattern] of [['DNS و زمان',/dns_|strategy|ntp_/],['شبکهٔ خصوصی و TUN',/^vpn_/],['QUIC و HTTP/2',/^h2_|quic_/],['Mux و انتقال',/mux_|fragment_/]]){
  html+='<details><summary>'+label+'</summary>'
  for(let [k,v] of Object.entries(s.values)){
   if(!pattern.test(k))continue
   const range=s.numbers[k],items=s.choices[k],id=' data-advanced="'+esc(k)+'" dir="ltr"'
   let input=items?'<select'+id+'>'+options(Object.fromEntries([...new Set([v,...items])].map(a=>[a,a||'پیش‌فرض'])),v)+'</select>':k==='vpn_private_ranges'?'<textarea'+id+'>'+esc(v)+'</textarea>':'<input'+id+' value="'+esc(v)+'" '+(range?'type="number" min="'+range[0]+'" max="'+range[1]+'"':/timeout|period|interval/.test(k)?'placeholder="5s"':'')+'>'
   html+='<label>'+esc(names[k]||k.replaceAll('_',' '))+input+'</label>'
  }
  html+='</details>'
 }
 panel('تنظیمات پیشرفته','<div id="edit" class="network"><p>تغییرات هسته در اتصال بعدی محلی کامل، پروکسی سیستم یا TUN اعمال می‌شوند.</p>'+html+B('saveexpert','ذخیرهٔ تغییرات','primary')+'</div>')
}
function networkAction(op){
 if(op==='viewSplit'||op==='viewExpert'){change({op});return true}
 if(op==='savesplit'){
  change({op:'split',engine:$('#tunEngine').value,vpn:$('#uplink').value,mode:$('#splitMode').value,apps:$('#splitApps').value,rules:pathDraft})
  return true
 }
 if(op==='saveexpert'){
  let values={}
  for(let el of $$('[data-advanced]')){
   if(!el.checkValidity()){el.reportValidity();return true}
   if(el.value!==expertDraft[el.dataset.advanced])values[el.dataset.advanced]=el.value
  }
  change({op:'expert',values});return true
 }
 if(op==='listener'){
  panel('پورت محلی Pulse','<div id="edit"><label>SOCKS و HTTP روی 127.0.0.1<input id="mixedPort" type="number" min="0" max="65535" value="'+(model.listener||0)+'"></label><p>صفر برای انتخاب خودکار. پورت ثابت باید بین ۱۰۲۴ و ۶۵۵۳۵ باشد و توسط برنامهٔ دیگری استفاده نشود.</p>'+B('savelistener','ذخیره','primary')+'</div>')
  return true
 }
 if(op==='savelistener'){change({op:'listener',port:$('#mixedPort').value});return true}
 if(op==='resetask'){panel('بازگردانی','<p>تنظیمات پیشرفته، پورت و تفکیک برنامه‌ها به مقادیر اولیه برگردند؟</p>'+B('resetexpert','بازگردانی','primary'));return true}
 if(op==='resetexpert'){change({op});return true}
 return false
}
