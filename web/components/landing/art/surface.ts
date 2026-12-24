import { clamp, glyphs } from "./particles";

export type Surface = NonNullable<ReturnType<typeof surface>>;

/** Cache glyphs as tiny high-resolution sprites, independent of fonts and viewport DPR. */
export function surface(canvas: HTMLCanvasElement) {
  const g = canvas.getContext("2d");
  const {width:w, height:h} = canvas.getBoundingClientRect();
  if (!g || !w || !h) return null;
  const ratio = Math.min(Math.max(1.7, devicePixelRatio || 1), 2.5, 4000/w);
  canvas.width = Math.round(w * ratio);
  canvas.height = Math.round(h * ratio);
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.imageSmoothingEnabled = true;
  const glyph = glyphs.map(d => {
    const tile = document.createElement("canvas");
    tile.width = tile.height = 40;
    const context = tile.getContext("2d")!;
    context.translate(20, 20);
    context.scale(3.5, 3.5);
    context.fillStyle = "#0a0a0a";
    context.fill(new Path2D(d), "evenodd");
    return tile;
  });
  function number(which: number, x: number, y: number, sz: number, opacity: number) {
    const dim = sz * 40 / 35;
    g!.globalAlpha = clamp(opacity);
    g!.drawImage(glyph[which], x - dim/2, y - dim/2, dim, dim);
  }
  return { w, h, g, number };
}
