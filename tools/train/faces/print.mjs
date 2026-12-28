// Print pages to images and write down each word with its place and its type.
//
// usage: node print.mjs PLAYWRIGHT_MODULE PAGE.html...
//
// PAGE.png is the page at 300 dots per inch. PAGE.json lists the words as
// [text, x, y, width, height in points, bold, italic].
import { pathToFileURL } from "node:url";
import { writeFileSync } from "node:fs";

const [module, ...pages] = process.argv.slice(2);
const { chromium } = (await import(pathToFileURL(module).href)).default;
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 816, height: 747 }, deviceScaleFactor: 300 / 96 });
for (const path of pages) {
  await page.goto(pathToFileURL(path).href);
  await page.evaluate(() => document.fonts.ready);
  const words = await page.evaluate(() => {
    const found = [];
    const walk = document.createTreeWalker(document.getElementById("p"), NodeFilter.SHOW_TEXT);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      const style = getComputedStyle(node.parentElement);
      if (node.parentElement.tagName === "STYLE") continue;
      for (const match of node.data.matchAll(/\S+/g)) {
        const range = document.createRange();
        range.setStart(node, match.index);
        range.setEnd(node, match.index + match[0].length);
        const boxes = range.getClientRects();
        if (boxes.length !== 1) continue;
        const box = boxes[0];
        if (box.right > 816 || box.bottom > 747) continue;
        found.push([match[0], ...[box.x, box.y, box.width, box.height].map((v) => +(v * 0.75).toFixed(2)),
          +(Number(style.fontWeight) >= 600), +(style.fontStyle === "italic")]);
      }
    }
    return found;
  });
  const stem = path.replace(/\.html$/, "");
  await page.screenshot({ path: `${stem}.png` });
  writeFileSync(`${stem}.json`, JSON.stringify(words));
}
await browser.close();
