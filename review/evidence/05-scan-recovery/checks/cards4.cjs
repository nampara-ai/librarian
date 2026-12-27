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
const a=JSON.parse(fs.readFileSync(process.argv[2]));
const slot=n=>n.toFixed(5);
const dp=a.dpbench.paddle.all, pb=a.parsebench.paddle, rn=a.parsebench_reference, ho=a.dpbench.paddle.holdout;
let dpRows=['overall','nid','teds','mhs'].map((k,i)=>[['Overall','Reading order','Tables','Headings'][i],dp[k].librarian,dp[k].nutrient]);
let pbRows=['grits_trm_composite','semantic_formatting','content_faithfulness'].map((k,i)=>[['Tables','Formatting','Text'][i],pb[k].full.score,rn[k]]);
let n=[...dpRows,...pbRows].filter(([,x,y])=>x>y).length;
rect(0,0,W,H,dark); flag();
let grad=ctx.createLinearGradient(765,0,1410,0);grad.addColorStop(0,dark);grad.addColorStop(1,'rgba(12,29,35,0)');rect(650,0,805,605,grad);
for(let i=0;i<3;i++)poly([[78+i*22,95],[96+i*22,42],[112+i*22,42],[94+i*22,95]],i==2?paper:orange);
txt('NAMPARA',175,87,39,paper,'sans','left',1.7);rect(420,47,2,42,'#787f86');txt('LIBRARIAN',450,87,39,paper,'sans','left',1.7);
txt(n+' OF 7',65,369,307,paper,'display','left',-4.2,930);
txt('FULL-SET SCORES AHEAD',81,470,77,orange,'display','left',0,999);
txt('4 logical CPUs    /    Selective local OCR',85,547,40,paper,'regular');
rect(0,600,1600,1077,paper);rect(0,600,1600,9,orange);
const gray='#535961',green='#07634b', red='#b33413';
function group(name,y,rows) {
 rect(80,y+21,13,41,green);
 txt(name,113,y+56,41,dark,'sans','left',-0.7);txt('LIBRARIAN',935,y+56,33,gray,'mono','right',1.2);txt('NUTRIENT',1251,y+56,33,gray,'mono','right',1.2);txt('GAP',1517,y+56,33,gray,'mono','right',1.2);
 rect(82,y+84,1436,3,'#33383a');
 rows.forEach(([label,x,b],i)=>{
   let y0=y+85+i*112;
   if(i%2===0)rect(82,y0+2,1436,110,'#e5ede9');
   txt(label,110,y0+75,53,dark,'regular','left',-1);
   txt(slot(x),935,y0+76,56,dark,'sans','right',-1);
   txt(slot(b),1251,y0+74,56,gray,'regular','right',-1);
   txt((x>b?'+':'')+slot(x-b),1504,y0+72,44,x>=b?green:red,'mono','right',-.7);
 })
}
group('OpenDataLoader',643,dpRows);group('ParseBench',1212,pbRows);
rect(0,1677,W,6,orange);txt('HELD-OUT HEADINGS   /   44 PAGES',82,1768,48,paper,'display','left',.3);
txt(slot(ho.mhs.librarian)+'  vs  '+slot(ho.mhs.nutrient),1517,1768,55,orange,'sans','right',-1.4);
rect(82,1807,1436,2,'#52555b');
txt('ParseBench uses visible link labels. With clickable URLs, text scores '+slot(a.parsebench.paddle_rich.content_faithfulness.full.score)+'.',82,1858,32,'#efefed','regular','left',0,1436);
txt('Nutrient references    /    stored outputs (ODL) and unverified DWS scores (ParseBench)',82,1911,32,'#d0d2d3','regular','left',0,1436);
txt('Internal tests   /   '+a.commit.slice(0,7)+'   /   PP-OCRv6   /   CPU only   /   26 DEC 2026',82,1968,29,soft,'mono','left',.4,1436);
const buf=C.toBuffer('image/png');
fs.writeFileSync('Librarian-Scan-Scorecard.png',buf);
sharp(buf).resize(710).png().toFile('preview4.png')
