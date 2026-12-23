(function () {
  'use strict';

  // Edit preview only. Invisible PDF text often covers the middle of printed
  // glyphs. Use the image to find the adjacent paper, following each line of
  // a block independently so a hanging indent doesn't consume another column.
  window.studioInk = function (page, image) {
    const {width, height} = page;
    let pixels, w, h, budget = 8000000;
    const clip = (x,a,b) => Math.max(a,Math.min(x,b));
    const middle = a => a.sort((x,y)=>x-y)[a.length>>1];

    function sample() {
      const canvas = document.createElement('canvas');
      const scale = Math.min(image.naturalWidth/width, 1900/Math.max(width,height));
      canvas.width = w = Math.max(1, Math.round(width*scale));
      canvas.height = h = Math.max(1, Math.round(height*scale));
      const context = canvas.getContext('2d');
      if (context) {
        try {
          context.drawImage(image,0,0,w,h);
          pixels = context.getImageData(0,0,w,h).data;
        } catch { /* Fall back to word boxes if the image is unreadable. */ }
      }
      canvas.width = canvas.height = 0;
    }

    function rows(block) {
      const lines = [];
      let line;
      for (const i of block.words || []) {
        const word = page.words?.[i];
        const r = word?.bbox;
        if (!r || r.w<=0 || r.h<=0) continue;
        const mid = r.y + r.h/2;
        const size = clip(word.size || r.h, r.h*.5, r.h*2);
        if (!line || Math.abs(mid-line.mid) > .52*Math.max(line.font,size) ||
            r.x>line.end+size*2 || r.x+r.w<line.x-size*2) {
          if (lines.length>=512) return [];
          line = {x:r.x, y:r.y, end:r.x+r.w, bottom:r.y+r.h, font:size, mid};
          lines.push(line);
        } else {
          line.x = Math.min(line.x,r.x);
          line.y = Math.min(line.y,r.y);
          line.end = Math.max(line.end,r.x+r.w);
          line.bottom = Math.max(line.bottom,r.y+r.h);
          line.font = Math.max(line.font,size);
        }
      }
      return lines;
    }

    function paint(r,cover) {
      const gap = r.font*.17;
      const fallback = () => cover({x:r.x,y:r.y,w:r.end-r.x,h:r.bottom-r.y});
      if (!pixels || budget<=0) return fallback();
      const x = clip(Math.floor((r.x-gap)*w/width),0,w-1);
      const end = clip(Math.ceil((r.end+gap)*w/width),x+1,w);
      let y = clip(Math.floor(r.y*h/height),0,h-1);
      let bottom = clip(Math.ceil(r.bottom*h/height),y+1,h);
      const pad = Math.ceil(.8*r.font*h/height);
      const lo = Math.max(0,y-pad);
      const hi = Math.min(h,bottom+pad);
      budget -= (end-x)*(hi-lo);
      if (budget<0) return fallback();
      // Sample the local stock. The median ignores isolated flecks and ink.
      const red=[],green=[],blue=[];
      for (let j=lo;j<hi;j+=Math.max(1,(hi-lo)>>3)) {
        for (let i=x;i<end;i+=Math.max(1,(end-x)>>4)) {
          const at=(j*w+i)*4;
          red.push(pixels[at]); green.push(pixels[at+1]); blue.push(pixels[at+2]);
        }
      }
      const rgb=[middle(red),middle(green),middle(blue)];
      const level = rgb[0]+rgb[1]+rgb[2];
      if (level<400) return fallback();
      function ink(j) {
        let count=0;
        for (let i=x;i<end;i++) {
          const at=(j*w+i)*4;
          if (pixels[at]+pixels[at+1]+pixels[at+2] < level-148 && ++count>=(end-x)*.003) return true;
        }
        return false;
      }
      while (y>lo && ink(y-1)) y--;
      while (bottom<hi && ink(bottom)) bottom++;
      cover({x:x*width/w, y:(y-1)*height/h, w:(end-x)*width/w, h:(bottom-y+2)*height/h},
        'rgb('+rgb.join(',')+')');
    }
    return (block,region,cover) => {
      if (!region) return;
      if (!block.words?.length || block.words.length>4096 || block.role==='table' || block.role==='picture') {
        cover(region); return;
      }
      if (w===undefined) sample();
      const lines=rows(block);
      if (lines.length) for (const line of lines) paint(line,cover);
      else cover(region);
    };
  };
})();
