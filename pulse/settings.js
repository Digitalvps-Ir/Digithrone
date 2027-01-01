Object.assign(captions,{
 test_concurrent:'تعداد آزمون هم‌زمان',url_test_timeout_ms:'مهلت پاسخ (میلی‌ثانیه)',ui_animations:'حرکت‌های رابط',traffic_graph_seconds:'بازهٔ نمودار (ثانیه)',traffic_graph_extras:'جزئیات بیشتر نمودار',
 mux_padding:'پوشش ترافیک Mux',mux_brutal:'کنترل ازدحام Brutal',fragment_default_on:'قطعه‌بندی پیش‌فرض',tls_tricks_default_on:'تنظیمات ویژهٔ TLS',quic_disable_path_mtu_discovery:'غیرفعال‌سازی تشخیص MTU در QUIC',use_mozilla_certs:'گواهی‌های موزیلا',dns_disable_expire:'نگه‌داری پاسخ‌های منقضی‌شده',dns_persist_cache:'حفظ کش بین اجراها',dns_predefined_enable:'نگاشت‌های دستی DNS',fakedns:'فعال‌سازی Fake DNS',fakeip_disable_ipv6:'غیرفعال‌سازی IPv6 در Fake IP',enable_ntp:'همگام‌سازی ساعت',xray_use_system_ca:'گواهی‌های سیستم در Xray',adblock_enable:'مسدودسازی تبلیغات',mux_concurrency:'درخواست هم‌زمان Mux',mux_max_connections:'حداکثر اتصال Mux',mux_min_streams:'حداقل جریان Mux',xray_mux_concurrency:'درخواست هم‌زمان Xray',xray_mux_max_connections:'حداکثر اتصال Xray',ntp_server_port:'پورت سرور زمان',dns_final_out:'مسیر پیش‌فرض DNS',log_level:'سطح گزارش هسته',xray_log_level:'سطح گزارش Xray',mux_protocol:'پروتکل Mux',dns_disable_cache:'غیرفعال کردن کش',dns_cache_capacity:'ظرفیت کش',vpn_ipv6:'IPv6 در تونل'
})
const spaces=[
 [0,'عمومی','sliders-horizontal'],[7,'برنامه‌ها و شبکه','cable'],[6,'مسیریابی','navigation'],[1,'DNS','globe-2'],[2,'تونل و هسته','cpu'],[3,'WireGuard','shield-check'],
 [5,'گزارش اتصال','terminal'],[9,'پشتیبان و بازیابی','history'],[4,'همهٔ تنظیمات','list-filter']
]
const entryPoints=[
 ['listener','پورت محلی','ethernet-port','port socks http localhost'],
 ['viewSplit','تفکیک برنامه‌ها','cable','split apps wifi ethernet lan اینترنت وای‌فای شبکه'],
 ['vpnList','VPN ویندوز','shield-check','PPTP L2TP IPsec'],
 ['resolver','سرورهای DNS','globe-2','dns https doh مستقیم'],
 ['viewExpert','تنظیمات پیشرفته','sliders-horizontal','ipv4 ipv6 دامنه آدرس dns mtu ntp mux'],
 ['recovery','مدیریت نسخهٔ پشتیبان','history','backup restore بازیابی'],
 ['resetask','بازنشانی تنظیمات','rotate-ccw','reset']
]
function setting(k,technical=false){
 const v=model.settings[k],range=model.limits[k],opts=model.choices?.[k]
 let text=captions[k]||k.replaceAll('_',' '),control=''
 const attrs=' data-pref="'+esc(k)+'" aria-label="'+esc(text)+'"'
 if(opts)control='<select dir="ltr"'+attrs+'>'+options(Object.fromEntries([...new Set([v,...opts])].map(x=>[x,x||'پیش‌فرض'])),v)+'</select>'
 else if(range)control='<input type="number" dir="ltr" required min="'+range[0]+'" max="'+range[1]+'" value="'+esc(v)+'"'+attrs+'>'
 else control='<input type="checkbox" role="switch"'+attrs+(v==='true'?' checked':'')+'>'
 return '<label class="pref" title="'+esc(k)+'"><span>'+esc(text)+(technical?'<small dir="ltr">'+esc(k)+'</small>':'')+'</span>'+control+'</label>'
}
function actionRow(op,detail='',label){
 const item=entryPoints.find(a=>a[0]===op)||spaces.filter(a=>'tab:'+a[0]===op)[0]
 return B(op,I(item[2],17)+'<span>'+esc(label||item[1])+'</span><bdi>'+esc(detail)+'</bdi>'+I('chevron-left',15),'prefLink')
}
function settingsPage(term=''){
 const items=[...new Set([...model.switches,...Object.keys(model.limits),...Object.keys(model.choices||{}),...Object.keys(captions)])].filter(k=>k in model.settings)
 const rows=(pattern)=>items.filter(k=>pattern.test(k)).map(k=>setting(k)).join('')
 const group=(title,body)=>body?'<div class="prefGroup"><h3>'+title+'</h3>'+body+'</div>':''
 const empty=msg=>'<div class="emptyPane">'+I('search',21)+'<p>'+msg+'</p></div>'
 const hint=msg=>'<p class="prefHint">'+msg+'</p>'
 const find=term.trim().toLowerCase().replaceAll('ي','ی').replaceAll('ك','ک')
 if(find||section===4){
  let links=find?entryPoints.filter(a=>a.join(' ').toLowerCase().includes(find)).map(a=>actionRow(a[0])).join(''):''
  const keys=[...new Set([...items,...model.keys])].filter(k=>(k+' '+(captions[k]||'')).toLowerCase().includes(find))
  const editable=keys.filter(k=>items.includes(k)).map(k=>setting(k,true)).join('')
  const readOnly=keys.filter(k=>!items.includes(k)).map(k=>'<div class="pref raw"><bdi>'+esc(k)+'</bdi><bdi>'+esc(model.settings[k]??'•••')+'</bdi></div>').join('')
  return group('دسترسی سریع',links)+group('قابل ویرایش',editable)+group('فقط خواندنی',readOnly)||empty('تنظیمی پیدا نشد. نام فارسی یا کلید انگلیسی را جست‌وجو کنید.')
 }
 switch(section){
 case 0:return group('اتصال',actionRow('listener',model.listener?'127.0.0.1:'+model.listener:'خودکار')+actionRow('viewSplit','Wi-Fi / Ethernet')+actionRow('vpnList','PPTP / L2TP'))+
  group('ظاهر',B('appearance',I(light?'sun':'moon')+'<span>تم برنامه</span><bdi>'+(light?'روشن':'تیره')+'</bdi>'+I('chevron-left',15),'prefLink')+rows(/^ui_animations$/))+
  group('آزمون اتصال',rows(/^(test_concurrent|url_test_timeout_ms)$/))
 case 1:return group('نام دامنه',actionRow('resolver','DoH')+actionRow('viewExpert','IPv4 / IPv6','انتخاب نسخهٔ IP و زمان پاسخ')+rows(/^(enable_dns_routing|dns_final_out|dns_use_hosts|dns_reverse_mapping|split_tunnel_dns)$/))+
 group('حافظهٔ موقت',rows(/^dns_.*(cache|optimistic|expire)/))+group('گزینه‌های بیشتر',rows(/^(?:remote_dns|direct_dns|dns_predefined|fakedns|fakeip)/))
 case 2:return group('تونل TUN',rows(/^(vpn_|enable_tun|disable_private)/))+group('هسته',actionRow('viewExpert','TUN / TLS / Mux')+rows(/^(adblock|use_mozilla|xray_use|tls_|quic_|fragment_)/))+
 group('اتصال‌های هم‌زمان',rows(/mux/))+group('ساعت سیستم',rows(/^.*ntp/))
 case 3:return group('DNS هر پروفایل',wireguardSettings())
 case 5:return group('رویدادها',events.length?events.map(x=>'<p class="event">'+esc(x)+'</p>').join(''):hint('هنوز اتصالی ثبت نشده است.'))+group('ثبت گزارش',rows(/log_level/))
 case 6:return group('مسیر فعال و قواعد',model.routeInfo.map(x=>'<div class="pref routeItem"><span><bdi>'+esc(x.name||'مسیر '+x.id)+'</bdi><small>'+x.rules+' قانون</small></span>'+(x.raw?B('rules:'+x.id,'ویرایش قواعد','soft'):'')+(model.settings.current_route_id==x.id?'<strong>'+I('check',15)+' فعال</strong>':B('route:'+x.id,'انتخاب','soft'))+'</div>').join('')||hint('هنوز مسیری وجود ندارد.'))
 case 7:return group('مسیر ترافیک',actionRow('viewSplit','Wi-Fi / Ethernet')+actionRow('tab:6','','قواعد مسیریابی')+actionRow('tab:1','DNS','نام دامنه'))+group('ترافیک و آمار',rows(/traffic|enable_stats/))
 case 9:return group('نسخهٔ محلی',actionRow('recovery',model.hasRestore?'موجود':'ایجاد نسخه'))+group('بازگردانی پروفایل‌ها',(model.modified||[]).map(id=>B('restore:'+id,'بازگردانی پروفایل '+id,'soft')).join(''))+group('بازگشت به پیش‌فرض',actionRow('resetask')+hint('پیش از بازنشانی، تنظیمات فعلی را پشتیبان بگیرید.'))
 }
}
function show(){
 vpnPage=false
 const current=spaces.find(x=>x[0]===section)
 $('#overlay').innerHTML='<div class="veil prefsVeil"><div class="dialog preferences" role="dialog" aria-modal="true" aria-label="تنظیمات DigiThrone"><div class="prefNav"><div class="prefBrand">'+brand()+'</div><nav aria-label="گروه تنظیمات">'+spaces.map(([i,label,icon])=>B('tab:'+i,I(icon,17)+label,i===section?'selected':'')).join('')+'</nav>'+B('viewExpert',I('settings-2')+'پیشرفته','morePrefs','تنظیمات پیشرفته')+'</div><div class="prefMain"><div class="title"><h2>'+current[1]+'</h2><div class="grow"></div><label class="prefFind">'+I('search',15)+'<input id="findSet" type="search" placeholder="جست‌وجوی تنظیمات" aria-label="جست‌وجوی تنظیمات" autocomplete="off"></label>'+ib('close','x','بستن')+'</div><div class="scroll" id="prefBody">'+settingsPage()+'</div><div class="prefFoot">'+I('circle-check',15)+'<span>تغییرات هسته در اتصال بعدی اعمال می‌شوند</span></div></div></div></div>'
 const selected=$('.preferences .selected')
 selected.setAttribute('aria-current','page')
 selected.focus({preventScroll:true})
 selected.scrollIntoView({block:'nearest',inline:'nearest'})
 $('#findSet').oninput=e=>{const el=$('#prefBody');el.innerHTML=settingsPage(e.target.value);el.scrollTop=0}
}
