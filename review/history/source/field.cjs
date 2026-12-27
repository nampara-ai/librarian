const fs=require('fs');
let src=fs.readFileSync('board.cjs','utf8').split("rect(0,0,W,H,bg);")[0];
eval(src+`
rect(0,0,W,H,bg);rect(0,0,970,10,full);rect(970,0,350,10,fast);
cap(56,74,'DOCUMENT PARSING     /     DEC 26, 2026',25);
cap(1260,74,'PRELIMINARY',25,fast,'end');
condensed(48,195,'DP-BENCH',128,fg,true);
condensed(525,195,'STANDINGS',128,fg,true);
add('<g transform="translate(1107 107) skewX(-14)">')
for(let i=0;i<6;i++)for(let j=0;j<3;j++)if(!((i+j)%2))rect(i*29,j*29,29,29,fg);
add('</g>');
rule(56,238,1264,238);
const colors=[full,'#B3C3D5',fast,'#F0F1F5','#B3C3D5'];
const names=['Librarian full','OpenDataLoader Hybrid','Librarian fast','Nutrient','Docling'];
const aa=[[94.5,96.3,93.8,88.9],[90.7,93.4,92.8,82.1],[90.4,93.4,80.9,84.6],[88.5,92.5,70.8,81.9],[88.2,89.8,88.7,82.4]];
const bb=[[94.3,95.9,92.2,88.0],[91.2,93.4,92.1,82.1],[89.1,92.9,74.3,81.9],[89.4,92.7,70.2,84.8],[87.9,89.5,85.5,82.0]];
function section(y,title,samp,counts,data,order){
  condensed(54,y+52,title,55,fg,true);txt(1260,y+48,samp,28,muted,'end');
  rect(50,y+87,1220,91,'#20303F');
  cap(73,y+141,'ENGINE',24,muted);
  const xs=[606,803,992,1180];
  for (let i=0;i<4;i++){txt(xs[i],y+124,['Overall','Order','Tables','Headings'][i],29,fg,'middle',700);txt(xs[i],y+158,'n = '+counts[i],24,muted,'middle')}
  for(let i=0;i<5;i++){
    let cy=y+226+i*92,idx=order[i],col=colors[idx];
    if(i%2===0)rect(50,cy-46,1220,91,floor);
    txt(74,cy+10,names[idx],idx===1?31:34,col,'start',700);
    for(let k=0;k<4;k++){let v=data[idx][k],x=xs[k];txt(x,cy+5,v.toFixed(1),37,col,'middle',700);rect(x-71,cy+21,142,7,line);rect(x-71,cy+21,142*v/100,7,col)}
  }
}
section(268,'ALL DOCUMENTS','Development + holdout   /   200 pages',[200,200,42,107],aa,[0,1,2,3,4]);
section(956,'HELD-OUT DOCUMENTS','Even-numbered documents   /   100 pages',[100,100,25,44],bb,[0,1,3,2,4]);
rule(56,1627,1264,1627);
txt(56,1676,'Scores out of 100. Librarian figures come from Claude’s interim report and',29,muted);
txt(56,1718,'the branch’s holdout results. Full mode used an earlier build. Competitor',29,muted);
txt(56,1760,'scores use the OpenDataLoader archive at 7af1d8f, including Docling.',29,muted);
fs.writeFileSync('field.svg','<svg xmlns="http://www.w3.org/2000/svg" width="'+W+'" height="'+H+'" viewBox="0 0 '+W+' '+H+'">'+els.join('')+'</svg>');`)
