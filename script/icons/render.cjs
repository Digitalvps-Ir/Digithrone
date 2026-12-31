// Run from the repository root with Node and @resvg/resvg-js 2.6.2.
// The Studio JSON packs are the editable sources. Optional argument: export directory.
const fs = require('node:fs'), path = require('node:path')
const {Resvg} = require('@resvg/resvg-js')
const root = 'res/branding'
const read = f => JSON.parse(fs.readFileSync(root+'/'+f, 'utf8'))
const {icons} = read('digithrone-ui-studio.json')
const brand = read('digithrone-studio.json').icons.route.body
const out = process.argv[2]
function save(file, content) {
  fs.mkdirSync(path.dirname(file), {recursive:true})
  fs.writeFileSync(file,content)
}
const svg = (body, n=24) => '<svg xmlns="http://www.w3.org/2000/svg" width="'+n+'" height="'+n+'" viewBox="0 0 '+n+' '+n+'">'+body+'</svg>'
function render(data,size) {
  return new Resvg(data,{fitTo:{mode:'width', value:size}}).render().asPng()
}
const themes = {dark:['#f4f4f7','#ff8097'],light:['#232534','#be1245']}
const paint = (body,[ink,accent]) => body.replaceAll('currentColor',ink).replaceAll('#fb496b',accent)
for (const [name,{body}] of Object.entries(icons)) {
  const size = name.startsWith('control-') ? 16 : 72
  // White is the foreground and red is the second ink. Qt resolves both at paint time.
  const mask = render(svg(paint(body,['#ffffff','#ff0000'])),size)
  save(root+'/motion/'+name+'.png',mask)
  if (['menu','menu-dots'].includes(name)) save(root+'/motion/'+name+'-compact.png',mask)
  if (['chev','menu-dots'].includes(name)) save(root+'/motion/'+name+'-light.png',render(svg(paint(body,['#414552','#414552'])),size))
  if (out) for (const [theme,colors] of Object.entries(themes)) {
    const source=svg(paint(body,colors))
    save(out+'/'+theme+'/svg/'+name+'.svg',source)
    save(out+'/'+theme+'/png/'+name+'.png',render(source,96))
  }
}
const logo = svg(brand,128)
save(root+'/digithrone-mark.svg',logo+'\n')
save(root+'/digithrone-mark.png',render(logo,512))
const sizes = [16,20,24,32,40,48,64,96,128,256]
const header = Buffer.alloc(6+16*sizes.length)
header.writeUInt16LE(1,2)
header.writeUInt16LE(sizes.length,4)
let pos = header.length
const layers=sizes.map((size,i) => {
  const png=render(logo,size)
  const p=6+i*16
  header[p]=header[p+1]=size%256
  header.writeUInt16LE(1,p+4)
  header.writeUInt16LE(32,p+6)
  header.writeUInt32LE(png.length,p+8)
  header.writeUInt32LE(pos,p+12)
  pos+=png.length
  return png
})
save(root+'/digithrone.ico',Buffer.concat([header,...layers]))
const states = {
  off:['#9397a7','M-10 0h20'],
  connecting:['#ffc450','M0-12V1l9 5'],
  core:['#40dfa5','M-10 0l7 7 14-15'],
  proxy:['#75bcff','M-10 0h20M2-8l8 8-8 8'],
  tun:['#ff6487','M0-12l10 4v7q0 8-10 13Q-10 7-10-1v-7Z']
}
for (const [state,[color,d]] of Object.entries(states)) {
  const badge='<g transform="translate(101 101)"><circle r="25" fill="'+color+'" stroke="#0c0d15" stroke-width="4"/><path d="'+d+'" stroke="#0c0d15" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" fill="none"/></g>'
  const artwork=svg(brand+badge,128)
  save(root+'/motion/tray-'+state+'.png',render(artwork,128))
  if(out) save(out+'/tray/'+state+'.svg',artwork)
}
if (out) {
  for (const f of ['digithrone-mark.svg','digithrone-mark.png','digithrone.ico','digithrone-ui-studio.json','digithrone-studio.json']) fs.copyFileSync(root+'/'+f,out+'/'+f)
  for(const [theme,colors] of Object.entries(themes)){
    const dark=theme==='dark'
    const text=(x,y,n,s,fill=colors[0])=>'<text x="'+x+'" y="'+y+'" font-size="'+n+'" font-family="DejaVu Sans" fill="'+fill+'">'+s+'</text>'
    let grid='<rect width="960" height="764" fill="'+(dark?'#101119':'#f8f9fc')+'"/><g transform="translate(40 26) scale(.6)">'+brand+'</g>'+text(135,62,27,'DigiThrone   /   Relay')+text(136,88,14,'DigitalVPS Motion Studio     ·     24 px grid',colors[1])
    Object.entries(icons).forEach(([name,{body}],i)=>{
      const x=95+(i%8)*110,y=168+Math.floor(i/8)*102
      grid+='<g transform="translate('+(x-18)+' '+(y-18)+') scale(1.5)">'+paint(body,colors)+'</g><g text-anchor="middle">'+text(x,y+47,12,name)+'</g>'
    })
    grid+='<g transform="translate(0 670)">'+text(50,44,15,'WINDOWS TRAY',colors[1])
    Object.keys(states).forEach((state,i)=>{
      const x=220+142*i
      grid+='<g transform="translate('+x+' 16) scale(.34)">'+fs.readFileSync(out+'/tray/'+state+'.svg','utf8')+'</g>'+text(x+52,44,14,state)
    })
    grid+='</g>'
    save(out+'/'+theme+'.png',render('<svg xmlns="http://www.w3.org/2000/svg" width="960" height="764">'+grid+'</svg>',960))
  }
}
