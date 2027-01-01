let ras={phase:0,items:[]},vpnTick=false,vpnPage=false
const phases=['قطع','در حال اتصال','متصل به ویندوز','در حال قطع','بازبینی شبکه','انتظار']
function vpnSend(op,params={}){
 const bytes=new TextEncoder().encode(JSON.stringify({op,...params}))
 if(bytes.length>8000)return toast('مقادیر ورودی طولانی هستند')
 send('workspace:'+btoa(String.fromCharCode(...bytes)))
}
function vpnPanel(){
 vpnPage=true
 const status=phases[ras.phase]||'—'
 let body='<div class="pref"><bdi>'+esc(ras.name||'Windows VPN')+'</bdi><b>'+status+'</b></div>'
 if(ras.phase===4)body+='<p>مسیر یا DNS ویندوز تغییر کرده است. فقط پس از بررسی قطع VPN و درستی شبکه تغییرات را تأیید کنید.</p>'+(ras.review?B('vpnAccept','شبکه را بررسی و تأیید کردم','soft'):'')
 else if(ras.phase===5)body+='<p>انتظار برای پایداری شبکه · <bdi id="vpnDelay">'+Number(ras.remaining)+'</bdi> ثانیه</p><p>تغییر مسیر یا نشانی شبکه زمان‌سنج را از ابتدا شروع می‌کند.</p>'+B('vpnStop','لغو اتصال','soft')
 else if(ras.phase)body+=B('vpnStop','قطع این اتصال','primary')
 else{
  body+='<div class="chips">'+B('vpnNew','افزودن پروفایل','primary')+B('vpnList','بازخوانی','soft')+'</div>'
  body+=ras.items.map((x,i)=>'<div class="pref"><bdi>'+esc(x.name)+'</bdi><small dir="ltr">'+(x.pptp?'PPTP':'L2TP/IPsec')+'</small>'+B('vpnPick:'+i,'اتصال','soft')+'</div>').join('')||'<p>پروفایل سازگار در حساب ویندوز پیدا نشد.</p>'
 }
 if(ras.result&&ras.phase===0)body+='<p role="alert">'+(['','شبکه مشغول است','بررسی امنیتی پروفایل رد شد','نام کاربری یا رمز ذخیره نشده','خطای ویندوز','مهلت اتصال تمام شد','شبکه تغییر کرده'][ras.result]||'اتصال انجام نشد')+' '+(ras.code||'')+'</p>'
 body+='<p>آزمایشی · پروفایل‌های حساب ویندوز با رمز ذخیره‌شده. اتصال می‌تواند مسیر اینترنت و ریموت را تغییر دهد. PPTP برای اطلاعات حساس مناسب نیست.</p>'
 panel('VPN ویندوز',body)
}
function vpnAction(op,id){
 if(!op.startsWith('vpn'))return false
 if(active!=null||busy)return toast('ابتدا اتصال DigiThrone را قطع کنید'),true
 if(op==='vpnNew'){
  vpnPage=false
  panel('پروفایل VPN ویندوز','<form id="edit" autocomplete="off"><label>نوع اتصال<select name="protocol"><option value="l2tp">L2TP/IPsec</option><option value="pptp">PPTP</option></select></label>'+
  [['name','نام'],['server','نشانی سرور'],['user','نام کاربری'],['password','رمز عبور'],['key','کلید مشترک IPsec · برای گواهی خالی بگذارید']].map(([k,l])=>'<label>'+l+'<input dir="auto" maxlength="255" autocomplete="off" name="'+k+'" type="'+(['password','key'].includes(k)?'password':'text')+'" '+(k==='key'?'':'required')+'></label>').join('')+
  '<label><input type="checkbox" name="full"> مسیر پیش‌فرض از VPN</label><p>اطلاعات در حساب VPN ویندوز ذخیره می‌شود. اتصال خودکار انجام نمی‌شود. PPTP قدیمی و ناامن است.</p>'+B('vpnCreate','ذخیره در ویندوز','primary')+'</form>')
  const f=$('#edit')
  f.onsubmit=e=>e.preventDefault()
  f.elements.protocol.onchange=()=>{const k=f.elements.key;k.value='';k.disabled=f.elements.protocol.value==='pptp';k.parentElement.hidden=k.disabled}
 }else if(op==='vpnCreate'){
  const f=$('#edit')
  if(!f.reportValidity())return true
  const fields=Object.fromEntries(new FormData(f))
  vpnSend(op,{...fields,key:fields.key||'',full:f.elements.full.checked})
  f.reset();$('#overlay').innerHTML=''
 }else if(op==='vpnPick'){
  vpnPage=false
  const x=ras.items[id]
  panel('تأیید اتصال','<p><bdi>'+esc(x.name)+'</bdi></p><p>'+(x.pptp?'PPTP ناامن است. ':'')+'مسیر اینترنت و DNS ممکن است تغییر کند و ارتباط ریموت قطع شود.</p><label class="pref"><input id="vpnWake" type="checkbox">یک تلاش برای اتصال مجدد پس از بیداری ویندوز</label><p>فقط برای این اتصال است. پس از تغییر شبکه، بازبینی ویندوز ممکن است لازم باشد.</p>'+B('vpnDial:'+id,'اتصال به VPN','primary')+B('vpnList','بازگشت','soft'))
 }else if(op==='vpnDial')vpnSend(op,{index:id,version:ras.version,confirmed:true,onWake:$('#vpnWake')?.checked===true})
 else vpnSend(op,{confirmed:op==='vpnAccept'})
 return true
}
function vpnReceive(v){
 vpnTick=false
 if(v.conflict)return toast('ابتدا VPN، پروکسی یا تونل فعال دیگر را قطع کنید')
 if(v.createError)return toast('ساخت پروفایل انجام نشد · خطای ویندوز '+v.createError)
 const previous=ras
 ras={...ras,...v}
 if(v.aborted)toast('اتصال معلق لغو شد. شبکه و وضعیت VPN ویندوز را بررسی کنید')
 if(v.phase===5&&$('#vpnDelay'))$('#vpnDelay').textContent=Number(v.remaining)
 if(v.created)toast('پروفایل در ویندوز ذخیره شد')
 if(v.items||!v.tick||vpnPage&&(previous.phase!==ras.phase||previous.review!==ras.review||previous.code!==ras.code))vpnPanel()
 if(previous.phase!==ras.phase)render()
}
setInterval(()=>{if(ras.phase&&!vpnTick&&!offline){vpnTick=true;vpnSend('vpnStatus')}},1000)
