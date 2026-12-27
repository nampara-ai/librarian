const {createCanvas,GlobalFonts}=require('@napi-rs/canvas'),fs=require('fs'), sharp=require('sharp');
for(let [fam,f] of Object.entries({display:'barlow-condensed/BarlowCondensed_700Bold_Italic',sans:'inter/Inter_700Bold',regular:'inter/Inter_400Regular',mono:'dm-mono/DMMono_400Regular'}))GlobalFonts.registerFromPath('/usr/share/fonts/truetype/artifacts/'+f+'.ttf',fam);
const W=1600,H=2000,S=1.5;
const C=createCanvas(W*S,H*S),ctx=C.getContext('2d');ctx.scale(S,S);
const dark='#0c1d23',paper='#f3f6ee',orange='#c2f869',soft='#a8b0b6';
const rect=(x,y,w,h,c)=>{ctx.fillStyle=c;ctx.fillRect(x,y,w,h)};
function txt(t,x,y,size,c=paper,f='sans',align='left',ls=0, mw=null){
 ctx.font=size+'px '+f;ctx.textAlign=align;ctx.fillStyle=c;ctx.letterSpacing=ls+'px';let w=ctx.measureText(t).width;ctx.fillText(t,x,y,mw||w+5);return w;
}
function poly(points,c){ctx.beginPath();for(let [x,y] of points)ctx.lineTo(x,y);ctx.closePath();ctx.fillStyle=c;ctx.fill()}
let read=stage=>JSON.parse(fs.readFileSync('script4/'+stage+'/summary.json')).groups;
let old=read('baseline'),now=read('candidate')
let red='#ff9168', mint='#0f755d', muted='#4a5e60';
let pct=x=>(100*x).toFixed(1)+'%', format=x=>x.toFixed(3);
let before=old.non_English.means.CER,after=now.non_English.means.CER;
rect(0,0,W,H,dark);
for(let i=0;i<3;i++)poly([[78+i*22,95],[96+i*22,42],[112+i*22,42],[94+i*22,95]],i==2?paper:orange);
txt('NAMPARA',175,87,39,paper,'sans','left',1.7);rect(420,47,2,42,'#787f86');txt('LIBRARIAN',450,87,39,paper,'sans','left',1.7);
txt('OCR   /   02',1516,83,36,soft,'mono','right');
txt('MULTILINGUAL SCANS',71,244,152,paper,'display','left',-1.5,1447);
txt('Mean character error across 32 synthetic pages',80,325,49,paper,'regular','left',-1);
txt(pct(before),67,542,200,paper,'display','left',-4,574);
poly([[645,447],[834,447],[779,392],[826,392],[901,465],[826,538],[779,538],[834,485],[645,485]],orange);
txt(pct(after),1500,542,200,orange,'display','right',-4,574);
txt('PRIOR SELECTIVE',84,620,34,paper,'mono','left',.7);txt('AUTOMATIC MULTILINGUAL',1513,620,34,orange,'mono','right',.7);
rect(0,677,1600,994,paper);rect(0,677,1600,8,orange);
txt('Text overlap by language',80,775,58,dark,'sans','left',-1.7);
txt('Character trigram F1    /    Higher is better',83,840,39,muted,'regular');
txt('PRIOR',1274,835,32,muted,'mono','right');txt('NEW',1515,835,32,mint,'mono','right');
rect(80,882,1436,3,dark);
let scripts=[['kan','Kannada'],['tam','Tamil'],['tel','Telugu'],['hin','Hindi'],['tha','Thai'],['arb','Arabic'],['sin','Sinhala'],['ben','Bengali']];
for(let [i,[k,name]] of scripts.entries()){
 let y=887+93*i,b=old[k].means.trigram_F1,a=now[k].means.trigram_F1;
 if(i%2===0)rect(80,y,1436,93,'#e4eae2');
 let x=388,w=635;
 txt(name,100,y+63,46,dark,'regular','left',-.6);
 rect(x,y+25,w,13,'#d4dfd8');rect(x,y+50,w,17,'#d4dfd8');
 rect(x,y+25,w*b,13,'#73818b');rect(x,y+50,w*a,17,mint);
 txt(format(b),1275,y+65,49,muted,'mono','right',-1);
 txt(format(a),1513,y+66,51,mint,'sans','right',-1);
}
rect(0,1671,1600,6,orange);
txt('16 improved     /     15 tied     /     1 declined',80,1771,64,orange,'display','left',-.2,1435);
txt('Four pages per language. Two clean and two degraded renders of different text.',80,1850,35,paper,'regular','left',0,1435);
txt('Unicode UDHR texts   /   Internal test   /   Local CPU OCR   /   Synthetic print',80,1905,35,paper,'regular','left',0,1435);
txt('903197c   vs   33467a8    /    26 DEC 2026',80,1965,29,soft,'mono','left',.6,1435);
const buf=C.toBuffer('image/png');fs.writeFileSync('Librarian-Multilingual-OCR.png',buf);sharp(buf).resize(600).png().toFile('script_preview4.png')
