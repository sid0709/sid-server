// Regenerate the binary field after a change to the Sid mark.
// Next's sharp dependency is also used by preview-assets.mjs.
import fs from "node:fs/promises";
import sharp from "sharp";
import { SID_MARK_PATH, SID_MARK_VIEWBOX } from "../components/sid-mark.ts";

const width = 1622;
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${width}" viewBox="${SID_MARK_VIEWBOX}"><path fill-rule="evenodd" d="${SID_MARK_PATH}"/></svg>`;
const pixels = await sharp(Buffer.from(svg)).ensureAlpha().extractChannel("alpha").raw().toBuffer();
const masks = [];
for (const [cols, rows] of [[43,33],[55,42],[67,51],[79,60]]) {
  const grid = [];
  for (let j = 0; j < rows; j++) {
    let line = "";
    for (let i = 0; i < cols; i++) {
      let a = 0;
      for (let h = -2; h <= 2; h++) for (let v = -2; v <= 2; v++) {
        const x = Math.floor((i + .5 + h*.18)*width/cols), y = Math.floor((j + .5 + v*.18)*width/rows);
        a += pixels[x + y*width]/6375;
      }
      line += a >= .45 ? "1" : "0";
    }
    grid.push(line);
  }
  masks.push(grid);
}
await fs.writeFile(new URL("../components/landing/art/masks.json", import.meta.url), JSON.stringify(masks));
