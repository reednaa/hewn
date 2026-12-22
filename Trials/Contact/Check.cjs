// Verify the local replay without a browser. Record its actual drawing
// commands as an SVG so the ground and boulder can be inspected offline.
const fs=require('node:fs'),vm=require('node:vm'),assert=require('node:assert/strict')
const html=fs.readFileSync('Output/Field/Ground.html','utf8')
const source=html.split('<script>')[1].split('</script>')[0]
const elements=Object.fromEntries([...html.matchAll(/ id="(.*?)"/g)].map(([_,key])=>[key,{checked:true}]))
const cv=elements.view
let drawing=[],path='',queue=[],capture=false,paint=0
const add=part=>{ if(capture)drawing.push(part) }
const point=(x,y)=>{
 assert(Number.isFinite(x)&&Number.isFinite(y))
 return x.toFixed(2)+' '+y.toFixed(2)
}
const ctx={
 globalAlpha:1,
 scale(){},beginPath(){path=''},closePath(){path+='Z'},
 lineTo(x,y){path+=(path?'L':'M')+point(x,y)},
 moveTo(x,y){path+='M'+point(x,y)},
 arc(x,y,r){path='M'+point(x-r,y)+'a'+r+' '+r+' 0 1 0 '+2*r+' 0a'+r+' '+r+' 0 1 0 '+(-2*r)+' 0'},
 fill(){add(`<path d="${path}" fill="${this.fillStyle}" opacity="${this.globalAlpha}"/>`)},
 stroke(){
  let color=this.strokeStyle
  const opacity=color.length===9?parseInt(color.slice(-2),16)/255:1
  add(`<path d="${path}" fill="none" stroke="${color.slice(0,7)}" stroke-width="${this.lineWidth}" stroke-linecap="${this.lineCap||'butt'}" opacity="${opacity}"/>`)
 },
 fillRect(x,y,w,h){
  if(x===0&&y===0){drawing=[];paint++}
  add(`<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${this.fillStyle}"/>`)
 },
 fillText(t,x,y){add(`<text x="${x}" y="${y}" font-size="14" fill="white">${t}</text>`)}
}
cv.clientWidth=1060;cv.getContext=()=>ctx
const environment={innerWidth:1200,document:{getElementById:id=>elements[id]},window:{},
 performance:{now:()=>0},requestAnimationFrame:f=>queue.push(f)}
vm.runInNewContext(source,environment,{timeout:3000})
assert(elements.time.max>120)
for(const id of ['rock','soil','tear','leaf','finish']){
 assert(!elements[id].disabled)
 elements[id].onclick()
 console.log(id,elements.t.textContent,elements.volume.textContent,elements.peak.textContent)
}
const end=elements.time.value
elements.run.onclick()
for(let n=0;n<=end+1&&queue.length;n++)queue.shift()(n*1000/15)
assert.equal(queue.length,0)
assert.equal(+elements.time.value,+end)
assert(paint>+end)
cv.clientWidth=350;environment.innerWidth=390
elements.leaves.checked=elements.branches.checked=false
environment.window.onresize()
elements.leaves.checked=elements.branches.checked=true
capture=true;cv.clientWidth=1060;environment.innerWidth=1200
environment.window.onresize()
const metrics=[['volume','Soil moved'],['down','Deepest dent'],['up','Highest rim'],['sprays','Sprays detached'],['breaks','Forks broken'],['peak','Peak contact'],['loss','Rock chipped']]
const stats=metrics.map(([key,label],i)=>`<g transform="translate(${40+i*153} 636)"><text font-size="22" fill="#f4f4e6">${elements[key].textContent}</text><text y="24" font-size="14" fill="#bbc9ca">${label}</text></g>`).join('')
const vector=`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1140 700" font-family="Helvetica Neue, sans-serif"><rect width="1140" height="700" fill="#101c20"/><text x="40" y="51" font-size="33" font-family="Georgia" fill="#f2f7e9">Under the crown</text><text x="1100" y="49" text-anchor="end" font-size="17" fill="#bbc9ca">${elements.t.textContent}</text><text x="40" y="86" font-size="16"><tspan fill="#ff9766">● Indentation</tspan><tspan dx="24" fill="#62d4e2">● Raised rim</tspan><tspan dx="24" fill="#caef85">● Leaf contact</tspan><tspan dx="24" fill="#ffdb83">⊕ Stone contact</tspan></text><svg x="40" y="110" width="1060" height="466" overflow="hidden">${drawing.join('')}</svg>${stats}</svg>`
fs.writeFileSync('build/Ground.svg',vector)
console.log('Scrub, playback, mobile size, layers and measurements passed.',paint,'views.')

