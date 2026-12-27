// Regenerate the editorial scorecard from the saved measurements.
// Node.js with Inkscape and the Inter, Barlow Condensed and DM Mono families.
const fs=require('node:fs'), path=require('node:path'), cp=require('node:child_process')
const check=require('node:assert/strict')
const root=path.resolve(__dirname,'../evidence/06-finish-line/checks')
const read=p=>fs.readFileSync(path.join(root,p),'utf8')
const dp=JSON.parse(read('race-nutrient.json')).paddle
const pb=JSON.parse(read('race-pb.json'))
const [keys,values]=read('nutrient-reference.csv').trim().split(/\r?\n/).map(r=>r.split(','))
const vendor=Object.fromEntries(keys.map((k,i)=>[k,values[i]]))
check.equal(vendor.Provider,'Nutrient DWS (Agentic)')
check.equal(vendor.Verified,'no')
const specs=[
 ['Overall','overall',200],
 ['Reading order','nid',200],
 ['Tables','teds',42],
 ['Headings','mhs',107],
 ['Tables','table',503,'Tables'],
 ['Formatting','text_formatting',456,'Semantic_Formatting'],
 ['Text fidelity','text_content',506,'Content_Faithfulness']
]
const rows=specs.map(([label,key,n,ref])=>{
 const v=ref?pb.recover[key].full:dp.all[key]
 check.equal(v.n,n)
 const a=100*(ref?v.score:v.librarian), b=ref?Number(vendor[ref]):100*v.nutrient
 check(a>b && a<=100 && b>=0)
 return {benchmark:ref?'ParseBench v1':'DP-Bench',label,key,n,a,b,diff:a-b}
})
const num=x=>x.toFixed(2), special=rows[2]
check.equal(num(special.diff),'13.31')
check.equal(pb.recover.text_formatting.full.cases,476)
check.equal(num(pb.recoverrich.text_content.full.score*100),'84.26')
const csv=['benchmark,metric,scored,librarian,nutrient_reference,difference_points',...rows.map(r=>[r.benchmark,r.label,r.n,r.a,r.b,r.diff].join(','))].join('\n')+'\n'
const W=1600,H=2000
const out=[], push=s=>out.push(s)
const paper='#f5f6f1',lime='#ceff39',cool='#b7c2cb',dark='#0b1119',muted='#a8bac9',dim='#36434e',warm='#ff784d'
function box(x,y,w,h,fill,more=''){push(`<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}" ${more}/>`)}
function line(x,y,x2,y2,stroke,width=2){push(`<path d="M${x} ${y} L${x2} ${y2}" stroke="${stroke}" stroke-width="${width}"/>`)}
function draw(d,fill,more=''){push(`<path d="${d}" fill="${fill}" ${more}/>`)}
function txt(x,y,t,s,fill=paper,w=700,f='Inter',a='start',space=0,italic=false){
 push(`<text x="${x}" y="${y}" text-anchor="${a}" fill="${fill}" style="font-family:'${f}';font-size:${s}px;font-weight:${w};font-style:${italic?'italic':'normal'};letter-spacing:${space}px;font-variant-numeric:tabular-nums;font-feature-settings:'tnum' 1">${t}</text>`)
}
const cap=(x,y,t,s=32,c=muted,a='start',l=1.1)=>txt(x,y,t,s,c,700,'Inter',a,l)
const head=(x,y,t,s,c=paper,space=0)=>txt(x,y,t,s,c,700,'Barlow Condensed','start',space,true)
const mono=(x,y,t,s,c=paper,a='start')=>txt(x,y,t,s,c,500,'DM Mono',a)
push(`<svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" xmlns="http://www.w3.org/2000/svg" role="img" aria-labelledby="title desc">
<title id="title">Librarian document parsing scores</title>
<desc id="desc">Librarian scores above the Nutrient references on seven selected full-set metrics using selective local OCR. Internal evaluation includes development pages. See scores.csv and README.md for methods and caveats.</desc>
<defs>
<linearGradient id="sky" x1="0%" y1="80%" x2="95%" y2="0%"><stop stop-color="#0b1119"/><stop offset=".63" stop-color="#15222f"/><stop offset="1" stop-color="#2a4256"/></linearGradient>
<linearGradient id="cloth"><stop stop-color="#3c505e"/><stop offset=".27" stop-color="#f8fcf9"/><stop offset=".47" stop-color="#9aadb7"/><stop offset=".60" stop-color="#51697e"/><stop offset=".85" stop-color="#eaf4ef"/><stop offset="1" stop-color="#fcfff4"/></linearGradient>
<linearGradient id="blackcloth"><stop stop-color="#101821"/><stop offset=".27" stop-color="#263645"/><stop offset=".57" stop-color="#020407"/><stop offset=".85" stop-color="#172534"/><stop offset="1" stop-color="#080b10"/></linearGradient>
<linearGradient id="fade"><stop stop-color="#111b26" stop-opacity="0"/><stop offset=".28" stop-color="#111b26"/><stop offset="1" stop-color="#111b26" stop-opacity="0"/></linearGradient>
<linearGradient id="shade" x1="0%" y1="0%" x2="0%" y2="100%"><stop stop-color="#0b1119" stop-opacity="0"/><stop offset="1" stop-color="#0b1119"/></linearGradient>
<clipPath id="banner"><rect width="1600" height="525"/></clipPath>
</defs>`)
box(0,0,W,H,dark)
push('<g clip-path="url(#banner)">')
box(0,0,W,530,'url(#sky)')
// A curved chequered flag, drawn on a common grid.
function pt(u,v){
 const x=963+777*u-133*v+28*Math.sin(5*u+1.3*v)
 const y=59-218*u+116*Math.sin(6*u-2.1)+v*(375+145*u+56*Math.cos(6*u+1.2)) + 33*Math.sin(7*u+1.9*v)
 return [x.toFixed(2),y.toFixed(2)].join(' ')
}
const edge=(x,y,X,Y)=>Array.from({length:8},(_,k)=>pt(x+(X-x)*k/8,y+(Y-y)*k/8))
push('<g>')
let flag=[]
for(let j=0;j<6;j++)for(let i=0;i<10;i++){
 const u=i/10,v=j/6,r=(i+1)/10,b=(j+1)/6
 const p='M'+[...edge(u,v,r,v),...edge(r,v,r,b),...edge(r,b,u,b),...edge(u,b,u,v)].join('L')+'Z'
 flag.push(p)
}
const basePath='M'+[...edge(0,0,.5,0),...edge(.5,0,1,0),...edge(1,0,1,1),...edge(1,1,.5,1),...edge(.5,1,0,1),...edge(0,1,0,0)].join('L')+'Z'
push('<defs><linearGradient id="white" href="#cloth" xlink:href="#cloth" gradientUnits="userSpaceOnUse" x1="872" y1="85" x2="1610" y2="240" xmlns:xlink="http://www.w3.org/1999/xlink"/><linearGradient id="black" href="#blackcloth" xlink:href="#blackcloth" gradientUnits="userSpaceOnUse" x1="872" y1="85" x2="1610" y2="240" xmlns:xlink="http://www.w3.org/1999/xlink"/></defs>')
draw(basePath,'url(#black)')
flag.forEach((d,i)=>{if((i+Math.floor(i/10))%2===0)draw(d,'url(#white)')})
push('</g>')
box(795,0,357,540,'url(#fade)')
box(0,246,W,286,'url(#shade)')
for(let i=0;i<3;i++){let x=1340+41*i; draw('M'+x+' 525 l174 -168 h29 l-174 168Z',lime)}
push('</g>')
for(let i=0;i<3;i++) draw('M'+(66+i*23)+' 77 l16 -40 h16 l-16 40Z',lime)
cap(159,72,'NAMPARA',37,paper,'start',2.5)
line(386,39,386,78,'#63727f',2)
cap(418,70,'DOCUMENT PARSING',30,cool,'start',2.9)
head(55,259,'LIBRARIAN',225,paper,-4)
head(54,465,'7/7',222,lime,-6)
txt(372,377,'selected scores above',63,paper,700,'Inter','start',-2.5)
txt(372,456,'Nutrient references',70,paper,700,'Inter','start',-2.8)
box(0,521,W,82,lime)
cap(68,575,'SELECTIVE LOCAL OCR',36,dark,'start',1)
cap(1530,575,'CPU ONLY    /    INTERNAL TEST',35,dark,'end',1)
const left=69, right=1532
const labels=[['METRIC',left,'start'],['N',573,'end'],['LIBRARIAN',902,'end'],['NUTRIENT',1218,'end'],['GAP  /  PTS',right,'end']]
for(let [t,x,side] of labels)cap(x,672,t,31,t==='LIBRARIAN'?lime:cool,side,1)
function group(y,t,tag){
 box(0,y,W,72,'#243342');box(0,y,12,72,lime)
 txt(left,y+50,t,40,paper,700,'Inter','start',-.8)
 mono(right,y+48,tag,31,cool,'end')
}
group(705,'OpenDataLoader  /  DP-Bench','ARCHIVED REFERENCE')
group(1189,'ParseBench v1  /  3 of 5 metrics','DWS AGENTIC  /  UNVERIFIED')
rows.forEach((r,i)=>{
 let y=i<4?777+i*103:1261+(i-4)*103
 const strong=i===2
 if(strong){box(0,y,W,103,'#1e2c22');box(0,y,12,103,lime)}
 else if(i!==0&&i!==4&&i!==3)line(left,y,right,y,dim,1.7)
 txt(left,y+69,r.label,49,strong?lime:paper,700,'Inter','start',-1.4)
 mono(573,y+66,r.n,40,muted,'end')
 txt(902,y+72,num(r.a),65,lime,700,'Inter','end',-2)
 txt(1218,y+70,num(r.b),59,paper,400,'Inter','end',-1.5)
 if(strong)draw('M1260 '+(y+86)+'l25 -69h279l-25 69Z',lime)
 txt(right,y+70,'+'+num(r.diff),58,strong?dark:lime,700,'Inter','end',-1.8)
})
line(left,1580,right,1580,'#70818a',2)
cap(left,1644,'SCORES OUT OF 100',33,paper)
mono(right,1644,'26 DEC 2026',32,cool,'end')
const lines=[
 'Full sets include development pages. N counts scored cases.',
 'Reserved DP-Bench headings (44 pages) scored 81.82 vs 84.83.',
 'ParseBench uses visible link labels. Clickable links score 84.26',
 'on text fidelity. Nutrient figures come from separate sources.',
]
lines.forEach((s,i)=>txt(left,1712+i*52,s,38,cool,400,'Inter','start',-.5))
line(left,1915,right,1915,dim,2)
mono(left,1968,'GITHUB.COM/NAMPARA-AI/LIBRARIAN',32,muted)
mono(right,1968,'BUILD  a697872',32,muted,'end')
push('</svg>')
fs.writeFileSync(path.join(__dirname,'scores.csv'),csv)
fs.writeFileSync(path.join(__dirname,'Librarian-Scorecard.svg'),out.join('\n')+'\n')
cp.execFileSync('inkscape',['Librarian-Scorecard.svg','--export-width=2400','--export-filename=Librarian-Scorecard.png'],{cwd:__dirname})
