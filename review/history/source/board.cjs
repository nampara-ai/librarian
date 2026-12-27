const fs=require('fs');
const fg='#F3F5F3', muted='#B4C1CC', bg='#101820', floor='#15212B', line='#32424D', full='#8EF1CB', fast='#FFBB71', grey='#8497A6';
let els=[];
const add=s=>els.push(s);
const rect=(x,y,w,h,c)=>add('<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" fill="'+c+'"/>');
const rule=(x,y,xx,yy,c=line,w=2)=>add('<path d="M'+x+' '+y+'L'+xx+' '+yy+'" stroke="'+c+'" stroke-width="'+w+'"/>');
const txt=(x,y,t,size,color=fg,anchor='start',w=400,font='Inter',spacing=0,i=false)=>add('<text x="'+x+'" y="'+y+'" style="font-family:'+font+';font-size:'+size+'px;font-weight:'+w+';font-style:'+(i?'italic':'normal')+';letter-spacing:'+spacing+'px;font-variant-numeric:tabular-nums" fill="'+color+'" text-anchor="'+anchor+'">'+t+'</text>');
const condensed=(x,y,t,size,col=fg,italic=false,a='start')=>txt(x,y,t,size,col,a,700,'Barlow Condensed',0,italic);
const cap=(x,y,t,size=25,col=muted,anchor='start')=>txt(x,y,t,size,col,anchor,700,'Inter',1.7);
const W=1320,H=1820;
rect(0,0,W,H,bg);
rect(0,0,970,10,full);rect(970,0,350,10,fast);
cap(56,74,'DOCUMENT PARSING     /     DEC 26, 2026',25);
cap(1260,74,'PRELIMINARY',25,fast,'end');
condensed(48,195,'LIBRARIAN',120,fg,true);
condensed(526,191,'vs',77,grey,true);
condensed(622,195,'NUTRIENT',120,fg,true);
add('<g transform="translate(1107 107) skewX(-14)">')
for(let i=0;i<6;i++)for(let j=0;j<3;j++)if(!((i+j)%2))rect(i*29,j*29,29,29,fg);
add('</g>');
rule(56,238,1264,238);
condensed(48,409,'+23.0',196,full,true);
cap(549,299,'BIGGEST LEAD    /    42 TABLE DOCUMENTS',25,full);
txt(547,365,'DP-Bench tables',52,fg,'start',700);
txt(549,419,'93.8 in full mode against Nutrient’s 70.8',34,muted);
rect(0,470,W,104,'#1F2E39');
cap(56,515,'SCORE OUT OF 100',24,fg);
txt(56,552,'Higher is better',25,muted);
cap(483,536,'NUTRIENT',23,muted,'middle');
cap(653,536,'FULL',23,full,'middle');
cap(795,536,'FAST',23,fast,'middle');
cap(1090,516,'GAP IN POINTS',23,fg,'middle');
txt(1090,551,'0 = Nutrient',25,muted,'middle');
const rows=[['Overall',200,945,904,885],['Reading order',200,963,934,925],['Tables',42,938,809,708],['Headings',107,889,846,819],['Tables',503,806,684,721],['Formatting',476,713,529,647],['Text fidelity',506,848,null,845]];
const zero=1056,scale=6.9;
function group(y,title,subtitle,start,end){
  condensed(56,y+57,title,48,fg,true);txt(1260,y+52,subtitle,25,muted,'end');rule(56,y+81,1264,y+81);
  for(let i=start;i<end;i++){
    let [n,num,f,a,b]=rows[i],top=y+82+(i-start)*115;
    if((i-start)%2===0)rect(0,top,W,114,floor);
    txt(56,top+53,n,36,fg,'start',700);txt(57,top+91,num+' '+(start===0?'documents':'pages'),26,muted);
    for(let [x,v,c] of [[483,b,muted],[653,f,full],[795,a,fast]])txt(x,top+73,v===null?'n/a':(v/10).toFixed(1),v===null?32:42,c,'middle',700);
    rule(zero,top,zero,top+115,grey,2);
    function bar(val,cy,c){
      if(val===null){txt(zero+14,cy+7,'Unscored',24,muted);return}
      const d=(val-b)/10,L=Math.abs(d)*scale;
      rect(zero+(d<0?-L:0),cy-10,L,20,c);
      const left=d<0;
      txt(zero+(left?-L-10:L+10),cy+10,(left?'−':'+')+Math.abs(d).toFixed(1),28,c,left?'end':'start',700);
    }
    bar(f,top+36,full);bar(a,top+80,fast);
  }
}
group(573,'DP-BENCH','OpenDataLoader scoring   /   all 200 documents',0,4);
group(1122,'PARSEBENCH','Version 1   /   all available cases per measure',4,7);
rule(56,1560,1264,1560);
rect(56,1600,21,21,full);txt(96,1620,'Full mode uses OCR and layout models. Its scores come from an earlier build.',29,fg);
rect(56,1650,21,21,fast);txt(96,1670,'Fast mode skips scans, so its text score was excluded.',29,fg);
txt(56,1738,'Librarian scores are from Claude’s interim report. Nutrient scores come from',28,muted);
txt(56,1778,'archived results and its unverified ParseBench entry. Gaps use rounded scores.',28,muted);
fs.writeFileSync('board.svg','<svg xmlns="http://www.w3.org/2000/svg" width="'+W+'" height="'+H+'" viewBox="0 0 '+W+' '+H+'">'+els.join('')+'</svg>');
