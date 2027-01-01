import re,json,base64
from pathlib import Path as P
root=P(__file__).resolve().parents[1]
r=root/'res'
n=P('node_modules')
def data(f,fmt): return 'data:'+fmt+';base64,'+base64.b64encode(f.read_bytes()).decode()
fonts=''.join('@font-face{font-family:'+name+';font-weight:'+str(weight)+';src:url('+data(r/f'font/{name}-{kind}.ttf','font/ttf')+')}' for name in ['Inter','Vazirmatn'] for weight,kind in [(400,'Regular'),(600,'SemiBold'),(700,'Bold')])
icons={k:v['body'] for k,v in json.loads((r/'branding/digithrone-ui-studio.json').read_text(encoding='utf-8'))['icons'].items()}
for k in 'layout-dashboard arrow-down-left arrow-up-right arrow-down arrow-up arrow-left arrow-right plus search gauge star chart-no-axes-combined clipboard-paste power chevron-down chevron-right chevron-left more-horizontal ellipsis vertical-ellipsis layers layers-3 check shield-check shield minus maximize-2 minimize-2 download upload map map-pin radio sliders-horizontal book-open command activity navigation compass zap wifi ethernet-port circle-help circle-check circle-dot dot list-filter list restart rotate-ccw timer history x panels-top-left panel-left panel-right keyboard link fingerprint triangle-alert scan-line cpu memory-stick cable wrench monitor hard-drive wind chart-spline folder-open cloud-download sorting signal globe-2 globe-lock file-up badge-check panel-left-close panel-left-open settings-2 circle-stop'.split():
 f=n/'lucide-static/icons'/(k+'.svg')
 if f.exists():icons[k]=re.sub(r'^[\s\S]*?<svg[^>]*>|</svg>','',f.read_text(encoding='utf-8')).strip()
if not all(icons.get(k) for k in ('x','search','cable','sliders-horizontal','chevron-left','arrow-right','power','settings')):raise RuntimeError('Incomplete UI icon set. Run npm ci before packaging.')
flags={'wg':data(r/'branding/wireguard-icon.png','image/png')}
for code in json.loads(P('earth.json').read_text(encoding='utf-8'))[0]:
 flags[code]=data(n/'flag-icons/flags/4x3'/(code.lower()+'.svg'),'image/svg+xml')
page='''<!doctype html><html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline';style-src 'unsafe-inline';font-src data:;img-src data:;connect-src 'none'"><title>DigiThrone</title><style>'''+fonts+P('style.css').read_text(encoding='utf-8')+P('settings.css').read_text(encoding='utf-8')+P('earth.css').read_text(encoding='utf-8')+'''</style><body><main id="app"></main><div id="overlay"></div><div id="notice"></div><script>'''+ 'const assets='+json.dumps([icons,flags,data(r/'branding/digithrone-mark.svg','image/svg+xml')],ensure_ascii=False).replace('</','<\\/')+';let initial="%%";\n'+P('advanced.js').read_text(encoding='utf-8')+'\n'+P('editor.js').read_text(encoding='utf-8')+'\n'+P('vpn.js').read_text(encoding='utf-8')+'\n'+P('app.js').read_text(encoding='utf-8')+'\n'+P('settings.js').read_text(encoding='utf-8')+'\nconst earthData='+P('earth.json').read_text(encoding='utf-8')+';\n'+P('earth.js').read_text(encoding='utf-8')+"\nrender();send('init')"+'</script></body></html>'
P('out/web').mkdir(parents=True,exist_ok=True)
P('out/web/Pulse.html').write_text(page.replace('%%','Pulse'),encoding='utf-8')
