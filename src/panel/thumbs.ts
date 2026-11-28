/** Small pictures of sprites for the build cards, cut from the same atlas the renderer uses. */
interface Frame {
  frame: { x: number; y: number; w: number; h: number };
}

let atlas: Promise<{ img: HTMLImageElement; frames: Record<string, Frame> } | null> | null = null;

function loadAtlas(): Promise<{ img: HTMLImageElement; frames: Record<string, Frame> } | null> {
  atlas ??= (async () => {
    try {
      const json = (await (await fetch("atlases/forest@2x.json")).json()) as { frames: Record<string, Frame> };
      const img = new Image();
      img.src = "atlases/forest@2x.png";
      await img.decode();
      return { img, frames: json.frames };
    } catch {
      return null;
    }
  })();
  return atlas;
}

/** A canvas showing sprite `key` fitted into size×size CSS pixels (blank if the atlas is unavailable). */
export function thumbnail(key: string, size: number): HTMLCanvasElement {
  const c = document.createElement("canvas");
  const dpr = window.devicePixelRatio || 1;
  c.width = Math.round(size * dpr);
  c.height = Math.round(size * dpr);
  c.style.width = `${size}px`;
  c.style.height = `${size}px`;
  c.className = "thumb";
  void loadAtlas().then((a) => {
    const f = a?.frames[key]?.frame;
    const ctx = c.getContext("2d");
    if (!a || !f || !ctx) return;
    const k = Math.min(c.width / f.w, c.height / f.h);
    const w = f.w * k;
    const h = f.h * k;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(a.img, f.x, f.y, f.w, f.h, (c.width - w) / 2, (c.height - h) / 2, w, h);
  });
  return c;
}
