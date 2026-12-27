const {createCanvas,GlobalFonts}=require('@napi-rs/canvas'),fs=require('fs'), sharp=require('sharp');
for(let [fam,f] of Object.entries({display:'barlow-condensed/BarlowCondensed_700Bold_Italic',sans:'inter/Inter_700Bold',regular:'inter/Inter_400Regular',mono:'dm-mono/DMMono_400Regular'}))GlobalFonts.registerFromPath('/usr/share/fonts/truetype/artifacts/'+f+'.ttf',fam);
const W=1600,H=1710,S=1.5;
const C=createCanvas(W*S,H*S),ctx=C.getContext('2d');ctx.scale(S,S);
const dark='#121419',paper='#f6f3eb',orange='#ff612c',soft='#a8b0b6';
const rect=(x,y,w,h,c)=>{ctx.fillStyle=c;ctx.fillRect(x,y,w,h)};
function txt(t,x,y,size,c=paper,f='sans',align='left',ls=0, mw=null){
 ctx.font=size+'px '+f;ctx.textAlign=align;ctx.fillStyle=c;ctx.letterSpacing=ls+'px';let w=ctx.measureText(t).width;ctx.fillText(t,x,y,mw||w+5);return w;
}
function poly(points,c){ctx.beginPath();for(let [x,y] of points)ctx.lineTo(x,y);ctx.closePath();ctx.fillStyle=c;ctx.fill()}
function flag(){
 let x0=670,y0=0,w=W-x0,h=603,im=ctx.createImageData(w*S,Math.ceil(h*S)),pix=im.data,i=0,seed=1234;
 for(let j=0;j<im.height;j++)for(let k=0;k<im.width;k++){
 let x=k/S+x0,y=j/S;
 let a=(x-1240)/132+.004*y+.11*Math.sin(y/110),b=y+0.34*(x-1120)+70*Math.sin(a*1.4)-20*Math.cos(a*2.8+y/122);
 let u=(x+0.25*y+48*Math.sin(a*1.6)+13*Math.sin(a*2.8)+11*Math.sin(b/145))/107;
 let v=(b+0.07*y*Math.sin(a*1.6)+.00017*(x-1310)*(x-1310))/99;
 let lum=.69+.22*Math.cos(a*1.52-.4)+.11*Math.sin(3*a)+.04*Math.sin(5*a+1)+.035*Math.cos(b/55);
 let tex=(((seed=seed*16807%2147483647)/2147483647)-.5)*13+4*Math.sin(4*x+2*y)*Math.sin(3*y-2*x);
 let f=((Math.floor(u)+Math.floor(v))&1)?240:28;
 let alpha=Math.min(1,Math.max(0,(x-710-y*.11)/410))*Math.min(1,Math.max(0,(603-y)/120));
 let c=f*lum+tex+12*Math.pow(Math.max(0,Math.cos(1.48*a-.3)),5);
 pix[i++]=c+3;pix[i++]=c+2;pix[i++]=c+(f==28?6:-4);pix[i++]=alpha*255;
 }
 ctx.putImageData(im,x0*S,0)
}
let get=n=>JSON.parse(fs.readFileSync('fresh-blind/'+n+'/summary.json')).cases['bare-selective'];
const base=get('baseline'),after=get('candidate'),u=after.paired.teds;
rect(0,0,W,H,dark);flag();
let fade=ctx.createLinearGradient(753,0,1400,0);fade.addColorStop(0,dark);fade.addColorStop(1,'rgba(18,20,25,0)');rect(650,0,810,606,fade);
for(let i=0;i<3;i++)poly([[78+i*22,95],[96+i*22,42],[112+i*22,42],[94+i*22,95]],i==2?paper:orange);
txt('NAMPARA',175,87,39,paper,'sans','left',1.7);rect(420,47,2,42,'#787f86');txt('LIBRARIAN',450,87,39,paper,'sans','left',1.7);
txt('+'+(100*u.change).toFixed(2),60,367,315,paper,'display','left',-3.3,865);
txt('TABLE SCORE POINTS',84,467,86,orange,'display');
txt('48 held-out table images    /    CPU only',84,548,42,paper,'regular');
rect(0,595,W,756,paper);rect(0,595,W,10,orange);
txt('TABLE SIMILARITY   /   TEDS × 100',82,692,41,dark,'sans','left',-.8);txt('HIGHER IS BETTER',1518,692,31,'#5b6064','mono','right',1.4);
for(let i=0;i<2;i++){
 let r=[base,after][i].all;
 let y=760+i*145;
 let c=[dark,orange][i], w=1290*r.teds;
 txt(i?'AFTER':'BEFORE',81,y+62,41,dark,'mono');
 rect(294,y,1040,82,'#dddcd6');rect(294,y,1040*r.teds,82,c);
 txt((r.teds*100).toFixed(2),1518,y+65,68,dark,'display','right',0);
}
rect(82,1048,1436,2,'#b7b5b1');
txt('TABLES DETECTED',84,1129,33,'#50545b','mono','left',1);
txt('PAIRED OUTCOMES',838,1129,33,'#50545b','mono','left',1);
rect(756,1098,2,191,'#bbb8b1');
txt(base.all.with_table+' → '+after.all.with_table+' of 48',77,1264,108,dark,'sans','left',-4,622);
txt(u.up+' improved   /   '+u.down+' declined',832,1208,53,dark,'sans','left',-2,683);
txt(u.ties+' unchanged',833,1275,49,'#52555b','regular','left',-1);
rect(0,1349,W,8,orange);
txt('95% INTERVAL FOR SCORE GAIN',83,1445,48,paper,'display','left',.35);
txt(u.interval95.map(v=>'+'+(v*100).toFixed(2)).join('  to  '),1520,1448,61,orange,'sans','right',-1.4);
rect(82,1491,1436,2,'#53565d');
txt('Locked sample from PubTabNet. Image-only crops, one per article. Same local OCR.',82,1548,33,paper,'regular','left',0,1435);
txt('Score measures table similarity. Exact numeric placement remains under review.',82,1602,33,'#dcdee0','regular','left',0,1435);
txt('Librarian internal test    /    46e70f4 to 903197c    /    26 DEC 2026',82,1662,30,soft,'mono','left',.3,1435);
let buf=C.toBuffer('image/png');
fs.writeFileSync('Librarian-Blind-Scans.png',buf);
sharp(buf).resize(680).png().toFile('scan-preview.png')
