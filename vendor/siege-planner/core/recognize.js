// Screenshot recognition. Pure: works on plain pixel arrays
// ({ width, height, data: RGBA bytes }), never on canvases or files.
//
// Pipeline: find the count boxes (the dark box with the stack size at the
// bottom of every tile) -> derive the tile rectangles and their grid ->
// match each tile against the unit portraits -> read the digits.

export const luminance = (data, i) => 0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2];

export function toGray(image) {
  const { width, height, data } = image;
  const gray = new Uint8Array(width * height);
  for (let p = 0, i = 0; p < gray.length; p += 1, i += 4) gray[p] = luminance(data, i);
  return { width, height, gray };
}

// ---------- count boxes ----------

// The inside of a count box is almost black. Lossy screenshots blur the frame,
// so no single threshold separates every box from a dark portrait around it.
const DARK_LEVELS = [10, 14, 18, 22, 28, 34, 44];
const BRIGHT = 100; // digits are near white

/**
 * Finds count boxes: connected dark regions whose bounding box is a filled
 * rectangle of the right shape, with bright digits inside and a lighter frame.
 * @returns {{x:number,y:number,w:number,h:number}[]}
 */
export function findCountBoxes(image, gray = toGray(image).gray) {
  const found = [];
  for (const level of DARK_LEVELS) {
    for (const box of findDarkBoxes(image, gray, level)) {
      const cx = box.x + box.w / 2;
      const cy = box.y + box.h / 2;
      const known = found.some((f) => cx > f.x && cx < f.x + f.w && cy > f.y && cy < f.y + f.h);
      if (!known) found.push(box);
    }
  }
  return found;
}

function findDarkBoxes(image, gray, DARK, maxH = Math.max(12, Math.round(image.height / 8))) {
  const { width, height } = image;
  const labels = new Int32Array(width * height);
  const stack = new Int32Array(width * height);
  const boxes = [];

  for (let start = 0; start < gray.length; start += 1) {
    if (labels[start] || gray[start] >= DARK) continue;
    let top = 0;
    stack[top++] = start;
    labels[start] = 1;
    let minX = width, maxX = 0, minY = height, maxY = 0, area = 0;
    while (top) {
      const p = stack[--top];
      const x = p % width;
      const y = (p - x) / width;
      area += 1;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
      if (x > 0 && !labels[p - 1] && gray[p - 1] < DARK) { labels[p - 1] = 1; stack[top++] = p - 1; }
      if (x < width - 1 && !labels[p + 1] && gray[p + 1] < DARK) { labels[p + 1] = 1; stack[top++] = p + 1; }
      if (y > 0 && !labels[p - width] && gray[p - width] < DARK) { labels[p - width] = 1; stack[top++] = p - width; }
      if (y < height - 1 && !labels[p + width] && gray[p + width] < DARK) { labels[p + width] = 1; stack[top++] = p + width; }
    }

    const w = maxX - minX + 1;
    const h = maxY - minY + 1;
    if (h < 7 || h > maxH || w < 12) continue;
    const aspect = w / h;
    if (aspect < 1.4 || aspect > 4.2) continue;
    if (area / (w * h) < 0.5) continue;
    if (minX < 1 || minY < 1 || maxX > width - 2 || maxY > height - 2) continue;

    // Bright digits inside.
    let bright = 0;
    for (let y = minY; y <= maxY; y += 1)
      for (let x = minX; x <= maxX; x += 1) if (gray[y * width + x] > BRIGHT) bright += 1;
    const brightShare = bright / (w * h);
    if (brightShare < 0.02 || brightShare > 0.45) continue;

    // The edge rows and columns of the box are dark, the frame around it is not.
    let edgeDark = 0, frameLight = 0, n = 0;
    for (let x = minX; x <= maxX; x += 1) {
      n += 2;
      if (gray[minY * width + x] < DARK) edgeDark += 1;
      if (gray[maxY * width + x] < DARK) edgeDark += 1;
      if (gray[(minY - 1) * width + x] >= DARK) frameLight += 1;
      if (gray[(maxY + 1) * width + x] >= DARK) frameLight += 1;
    }
    for (let y = minY; y <= maxY; y += 1) {
      n += 2;
      if (gray[y * width + minX] < DARK) edgeDark += 1;
      if (gray[y * width + maxX] < DARK) edgeDark += 1;
      if (gray[y * width + minX - 1] >= DARK) frameLight += 1;
      if (gray[y * width + maxX + 1] >= DARK) frameLight += 1;
    }
    if (edgeDark / n < 0.65 || frameLight / n < 0.8) continue;

    boxes.push({ x: minX, y: minY, w, h });
  }
  return boxes;
}

// ---------- grid ----------

// Layout constants, measured on screenshots. Everything scales with the
// width of a count box, so the same numbers work at any resolution.
const PITCH_X = 2.845; // tile-to-tile distance in a row, in box widths
const PITCH_Y_RATIO = 0.87; // row distance / column distance
const TILE_W = 0.955; // tile size in pitch units
const TILE_H = 0.82;
const BOX_CENTRE_Y = 0.81; // where the box centre sits inside the tile (0 = top, 1 = bottom)

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

/**
 * Groups count boxes into blocks: rectangular lattices of tiles.
 * Boxes of a different size than the most common one are dropped (the hotbar
 * shows the same army in small).
 * @returns {{ pitchX:number, pitchY:number, boxW:number, boxH:number, blocks: {cells:object[], cols:number, rows:number, x:number, y:number}[] }}
 */
export function buildGrid(boxes) {
  if (boxes.length === 0) return null;

  // Keep the largest group of boxes with about the same size.
  let best = [];
  for (const ref of boxes) {
    const same = boxes.filter((b) => Math.abs(b.w - ref.w) <= ref.w * 0.12 && Math.abs(b.h - ref.h) <= ref.h * 0.2);
    if (same.length > best.length || (same.length === best.length && same.length && ref.w > best[0].w)) best = same;
  }
  const boxW = median(best.map((b) => b.w));
  const boxH = median(best.map((b) => b.h));
  const centres = best
    .map((b) => snapHeight(b, boxH))
    .map((b) => ({ box: b, cx: b.x + b.w / 2, cy: b.y + b.h / 2 }));

  // Refine the pitch from neighbouring boxes when there are any.
  let pitchX = boxW * PITCH_X;
  const dxs = [];
  for (const a of centres)
    for (const b of centres) {
      const dx = b.cx - a.cx;
      if (Math.abs(b.cy - a.cy) < boxH / 2 && Math.abs(dx - pitchX) < pitchX * 0.12) dxs.push(dx);
    }
  if (dxs.length) pitchX = median(dxs);
  let pitchY = pitchX * PITCH_Y_RATIO;
  const dys = [];
  for (const a of centres)
    for (const b of centres) {
      const dy = b.cy - a.cy;
      if (Math.abs(b.cx - a.cx) < boxW / 2 && Math.abs(dy - pitchY) < pitchY * 0.12) dys.push(dy);
    }
  if (dys.length) pitchY = median(dys);

  // Two boxes belong to the same block if they sit a whole number of cells apart.
  const TOLERANCE = 0.16;
  const linked = (a, b) => {
    const kx = (b.cx - a.cx) / pitchX;
    const ky = (b.cy - a.cy) / pitchY;
    return (
      Math.abs(kx - Math.round(kx)) < TOLERANCE &&
      Math.abs(ky - Math.round(ky)) < TOLERANCE &&
      Math.abs(Math.round(kx)) <= 3 &&
      Math.abs(Math.round(ky)) <= 2
    );
  };
  const blockOf = centres.map((_, i) => i);
  const find = (i) => (blockOf[i] === i ? i : (blockOf[i] = find(blockOf[i])));
  for (let i = 0; i < centres.length; i += 1)
    for (let j = i + 1; j < centres.length; j += 1)
      if (linked(centres[i], centres[j])) blockOf[find(i)] = find(j);

  const byRoot = new Map();
  centres.forEach((c, i) => {
    const root = find(i);
    if (!byRoot.has(root)) byRoot.set(root, []);
    byRoot.get(root).push(c);
  });

  const blocks = [...byRoot.values()].map((members) => {
    const origin = members.reduce((a, b) => (b.cx + b.cy * 4 < a.cx + a.cy * 4 ? b : a));
    const cells = members.map((m) => ({
      col: Math.round((m.cx - origin.cx) / pitchX),
      row: Math.round((m.cy - origin.cy) / pitchY),
      cx: m.cx,
      cy: m.cy,
      box: m.box,
    }));
    const minCol = Math.min(...cells.map((c) => c.col));
    const minRow = Math.min(...cells.map((c) => c.row));
    for (const c of cells) {
      c.col -= minCol;
      c.row -= minRow;
    }
    // Best-fit position of cell (0, 0).
    const x = median(cells.map((c) => c.cx - c.col * pitchX));
    const y = median(cells.map((c) => c.cy - c.row * pitchY));
    return {
      cells,
      cols: Math.max(...cells.map((c) => c.col)) + 1,
      rows: Math.max(...cells.map((c) => c.row)) + 1,
      x,
      y,
    };
  });

  blocks.sort((a, b) => a.x - b.x || a.y - b.y);
  return { pitchX, pitchY, boxW, boxH, blocks };
}

/** The tile rectangle that belongs to a count box centred at (cx, cy). */
export function tileRect(grid, cx, cy) {
  const w = grid.pitchX * TILE_W;
  const h = grid.pitchX * TILE_H;
  return { x: cx - w / 2, y: cy - h * BOX_CENTRE_Y, w, h };
}

// ---------- portrait matching ----------

export const TEMPLATE_W = 40;
export const TEMPLATE_H = 34;

// Ignore the tile frame and the count box when comparing.
const MASK = (() => {
  const mask = new Uint8Array(TEMPLATE_W * TEMPLATE_H);
  for (let y = 0; y < TEMPLATE_H; y += 1)
    for (let x = 0; x < TEMPLATE_W; x += 1) {
      const u = (x + 0.5) / TEMPLATE_W;
      const v = (y + 0.5) / TEMPLATE_H;
      const frame = u < 0.08 || u > 0.92 || v < 0.08 || v > 0.92;
      const box = u > 0.24 && u < 0.76 && v > 0.64;
      mask[y * TEMPLATE_W + x] = frame || box ? 0 : 1;
    }
  return mask;
})();

/** Summed-area tables for the three colour channels of a region of the image. */
function integrals(image, region) {
  const x0 = Math.max(0, Math.floor(region.x));
  const y0 = Math.max(0, Math.floor(region.y));
  const x1 = Math.min(image.width, Math.ceil(region.x + region.w));
  const y1 = Math.min(image.height, Math.ceil(region.y + region.h));
  const w = Math.max(0, x1 - x0);
  const h = Math.max(0, y1 - y0);
  const stride = w + 1;
  const sums = [0, 1, 2].map(() => new Float64Array(stride * (h + 1)));
  for (let y = 0; y < h; y += 1) {
    const row = [0, 0, 0];
    for (let x = 0; x < w; x += 1) {
      const i = ((y + y0) * image.width + x + x0) * 4;
      for (let c = 0; c < 3; c += 1) {
        row[c] += image.data[i + c];
        sums[c][(y + 1) * stride + x + 1] = sums[c][y * stride + x + 1] + row[c];
      }
    }
  }
  return { x0, y0, w, h, stride, sums };
}

/** Bilinear lookup in a summed-area table, so sub-pixel rectangles work. */
function sumAt(table, stride, w, h, x, y) {
  const cx = Math.min(Math.max(x, 0), w);
  const cy = Math.min(Math.max(y, 0), h);
  const xi = Math.min(Math.floor(cx), w - 1 < 0 ? 0 : w - 1);
  const yi = Math.min(Math.floor(cy), h - 1 < 0 ? 0 : h - 1);
  const fx = cx - xi;
  const fy = cy - yi;
  const a = table[yi * stride + xi];
  const b = table[yi * stride + xi + 1];
  const c = table[(yi + 1) * stride + xi];
  const d = table[(yi + 1) * stride + xi + 1];
  return a * (1 - fx) * (1 - fy) + b * fx * (1 - fy) + c * (1 - fx) * fy + d * fx * fy;
}

/** Resamples a rectangle to the template size by area averaging and normalizes it. */
function sample(int, rect) {
  const out = new Float32Array(TEMPLATE_W * TEMPLATE_H * 3);
  const cw = rect.w / TEMPLATE_W;
  const ch = rect.h / TEMPLATE_H;
  const { stride, w, h, sums } = int;
  for (let ty = 0; ty < TEMPLATE_H; ty += 1) {
    const ya = rect.y - int.y0 + ty * ch;
    for (let tx = 0; tx < TEMPLATE_W; tx += 1) {
      const xa = rect.x - int.x0 + tx * cw;
      const o = (ty * TEMPLATE_W + tx) * 3;
      for (let c = 0; c < 3; c += 1) {
        const t = sums[c];
        out[o + c] =
          (sumAt(t, stride, w, h, xa + cw, ya + ch) - sumAt(t, stride, w, h, xa, ya + ch) -
            sumAt(t, stride, w, h, xa + cw, ya) + sumAt(t, stride, w, h, xa, ya)) / (cw * ch);
      }
    }
  }
  return normalize(out);
}

/** Zero mean, unit length over the masked pixels; masked-out pixels become 0. */
function normalize(vector) {
  let sum = 0;
  let n = 0;
  for (let p = 0; p < MASK.length; p += 1)
    if (MASK[p]) {
      sum += vector[p * 3] + vector[p * 3 + 1] + vector[p * 3 + 2];
      n += 3;
    }
  const mean = sum / n;
  let energy = 0;
  for (let p = 0; p < MASK.length; p += 1)
    for (let c = 0; c < 3; c += 1) {
      const i = p * 3 + c;
      vector[i] = MASK[p] ? vector[i] - mean : 0;
      energy += vector[i] * vector[i];
    }
  const scale = energy > 0 ? 1 / Math.sqrt(energy) : 0;
  for (let i = 0; i < vector.length; i += 1) vector[i] *= scale;
  vector.contrast = Math.sqrt(energy / n);
  return vector;
}

/**
 * Turns a portrait image into a matching template.
 * @param {{width:number,height:number,data:Uint8ClampedArray}} image
 */
export function makeTemplate(unitId, image) {
  const int = integrals(image, { x: 0, y: 0, w: image.width, h: image.height });
  return { unitId, vector: sample(int, { x: 0, y: 0, w: image.width, h: image.height }) };
}

const dot = (a, b) => {
  let sum = 0;
  for (let i = 0; i < a.length; i += 1) sum += a[i] * b[i];
  return sum;
};

const place = (rect, scale, sx, sy) => {
  const w = rect.w * scale;
  const h = rect.h * scale;
  return { x: rect.x + (rect.w - w) / 2 + sx * rect.w, y: rect.y + (rect.h - h) / 2 + sy * rect.h, w, h };
};

const placements = (scales, shifts) =>
  scales.flatMap((scale) => shifts.flatMap((sx) => shifts.map((sy) => [scale, sx, sy])));
const COARSE = placements([0.94, 1], [-0.03, 0]);
const FINE = placements([0.94, 0.97, 1, 1.03], [-0.06, -0.03, 0, 0.03, 0.06]);
const SHORTLIST = 4;

/**
 * Compares the tile around `rect` with every template. A few placements
 * narrow the field to a shortlist; small shifts and scales are then tried
 * for those only. `quick` skips the second step.
 * Returns candidates sorted by score (1 = identical).
 */
export function matchTile(image, rect, templates, quick = false) {
  const margin = rect.w * 0.2;
  const int = integrals(image, { x: rect.x - margin, y: rect.y - margin, w: rect.w + 2 * margin, h: rect.h + 2 * margin });
  const best = new Map();
  const run = (list, pool) => {
    for (const [scale, sx, sy] of list) {
      const placed = place(rect, scale, sx, sy);
      const vector = sample(int, placed);
      for (const template of pool) {
        const score = dot(vector, template.vector);
        const known = best.get(template);
        if (!known || score > known.score) best.set(template, { unitId: template.unitId, score, rect: placed });
      }
    }
  };
  const ranked = () => [...best.values()].sort((a, b) => b.score - a.score);
  run(COARSE, templates);
  if (quick) return ranked();
  const shortlist = new Set(ranked().slice(0, SHORTLIST).map((c) => c.unitId));
  run(FINE, templates.filter((t) => shortlist.has(t.unitId)));
  return ranked();
}

/** The normalized pixels of a tile, to store as an extra template after a correction. */
export function tileVector(image, rect) {
  return sample(integrals(image, rect), rect);
}

// ---------- counts ----------
//
// A count box is first resampled to a fixed height, so the same code and
// thresholds work for a 12 px box and a 60 px box.

export const GLYPH_W = 10;
export const GLYPH_H = 12;
const PATCH_H = 28;

/** Which digit template set fits a count box of this height (in screenshot pixels). */
export const sizeClass = (boxHeight) => (boxHeight < 15 ? 'tiny' : boxHeight < 24 ? 'small' : 'large');

/** The inside of a count box, resampled to PATCH_H rows. */
export function boxPatch(gray, width, box) {
  const scale = box.h / PATCH_H;
  const w = Math.max(1, Math.round(box.w / scale));
  const sx = box.w / w;
  const data = new Float32Array(w * PATCH_H);
  const at = (x, y) => {
    const cx = Math.min(Math.max(x, box.x), box.x + box.w - 1);
    const cy = Math.min(Math.max(y, box.y), box.y + box.h - 1);
    return gray[cy * width + cx];
  };
  for (let ty = 0; ty < PATCH_H; ty += 1)
    for (let tx = 0; tx < w; tx += 1) {
      let value;
      if (scale <= 1) {
        // Enlarging: bilinear interpolation around the pixel centre.
        const fx = box.x + (tx + 0.5) * sx - 0.5;
        const fy = box.y + (ty + 0.5) * scale - 0.5;
        const x0 = Math.floor(fx), y0 = Math.floor(fy);
        const ax = fx - x0, ay = fy - y0;
        value =
          at(x0, y0) * (1 - ax) * (1 - ay) + at(x0 + 1, y0) * ax * (1 - ay) +
          at(x0, y0 + 1) * (1 - ax) * ay + at(x0 + 1, y0 + 1) * ax * ay;
      } else {
        // Shrinking: average over the covered source pixels.
        const xa = box.x + tx * sx, xb = xa + sx, ya = box.y + ty * scale, yb = ya + scale;
        let sum = 0, weight = 0;
        for (let y = Math.floor(ya); y < Math.ceil(yb); y += 1)
          for (let x = Math.floor(xa); x < Math.ceil(xb); x += 1) {
            const cover = (Math.min(x + 1, xb) - Math.max(x, xa)) * (Math.min(y + 1, yb) - Math.max(y, ya));
            sum += at(x, y) * cover;
            weight += cover;
          }
        value = sum / weight;
      }
      data[ty * w + tx] = value;
    }
  let max = 0;
  for (const v of data) if (v > max) max = v;
  return { w, h: PATCH_H, data, max };
}

/**
 * The rows the digits can occupy: always the same part of the box. The game
 * uses old-style figures (0, 1 and 2 are low, 6 and 8 rise, 3, 4, 5, 7 and 9
 * hang below the line), so a band fitted to the ink would shift from box to
 * box and the same digit would look different each time.
 * Returns null for a box without any ink.
 */
export function digitBand(patch) {
  const level = Math.max(45, patch.max * 0.3);
  const band = { y0: Math.round(PATCH_H * 0.08), y1: Math.round(PATCH_H * 0.92) - 1 };
  for (let y = band.y0; y <= band.y1; y += 1)
    for (let x = 0; x < patch.w; x += 1) if (patch.data[y * patch.w + x] > level) return band;
  return null;
}

/** For every column: the share of band rows that carry ink (0..1). */
function columnInk(patch, band) {
  const level = Math.max(60, patch.max * 0.42);
  const rows = band.y1 - band.y0 + 1;
  const ink = new Float32Array(patch.w);
  const upper = new Uint8Array(patch.w); // ink in the upper half: the thousands dot has none
  for (let x = 0; x < patch.w; x += 1) {
    let n = 0;
    for (let y = band.y0; y <= band.y1; y += 1)
      if (patch.data[y * patch.w + x] > level) {
        n += 1;
        if (y < band.y0 + rows * 0.55) upper[x] = 1;
      }
    ink[x] = n / rows;
  }
  // In blurry screenshots the box frame can leak into the patch as a bright
  // line down the full height at the left or right edge. Digits never reach
  // the top and bottom rows, so such a column is not text.
  const edge = Math.ceil(patch.w * 0.12);
  for (let x = 0; x < patch.w; x += 1) {
    if (x >= edge && x < patch.w - edge) continue;
    let lit = 0;
    for (let y = 0; y < patch.h; y += 1) if (patch.data[y * patch.w + x] > level) lit += 1;
    if (lit >= patch.h * 0.85) {
      ink[x] = 0;
      upper[x] = 0;
    }
  }
  return { ink, upper };
}

const GLYPH_SPAN = 16; // patch columns a glyph vector covers; wider than any digit

/**
 * The glyph in columns [x0, x1) of the band as a normalized vector (zero
 * mean, unit length). The patch has a fixed height, so digits have a fixed
 * size: the glyph is not stretched, only centred in a window of GLYPH_SPAN
 * columns. Everything outside [x0, x1) is blanked, so neighbours do not
 * intrude, and a column more or less at the sides barely changes the vector.
 */
export function patchGlyph(patch, band, x0, x1) {
  const out = new Float32Array(GLYPH_W * GLYPH_H);
  const cw = GLYPH_SPAN / GLYPH_W;
  const chh = (band.y1 - band.y0 + 1) / GLYPH_H;
  const left = (x0 + x1) / 2 - GLYPH_SPAN / 2;
  for (let ty = 0; ty < GLYPH_H; ty += 1)
    for (let tx = 0; tx < GLYPH_W; tx += 1) {
      const xa = left + tx * cw, xb = xa + cw, ya = band.y0 + ty * chh, yb = ya + chh;
      let sum = 0;
      for (let y = Math.floor(ya); y < Math.ceil(yb); y += 1)
        for (let x = Math.max(x0, Math.floor(xa)); x < Math.min(x1, Math.ceil(xb)); x += 1) {
          if (x < 0 || x >= patch.w || y < 0 || y >= patch.h) continue;
          const cover = (Math.min(x + 1, xb) - Math.max(x, xa)) * (Math.min(y + 1, yb) - Math.max(y, ya));
          sum += patch.data[y * patch.w + x] * cover;
        }
      out[ty * GLYPH_W + tx] = sum / (cw * chh);
    }
  let mean = 0;
  for (const v of out) mean += v;
  mean /= out.length;
  let energy = 0;
  for (let k = 0; k < out.length; k += 1) {
    out[k] -= mean;
    energy += out[k] * out[k];
  }
  const norm = energy > 0 ? 1 / Math.sqrt(energy) : 0;
  for (let k = 0; k < out.length; k += 1) out[k] *= norm;
  return out;
}

/**
 * Cuts a sharp patch into digits at its empty columns; the thousands dot is
 * dropped. Used to label training glyphs; reading uses readCount.
 * @returns {{x0:number,x1:number}[]} column ranges, left to right
 */
export function cutAtGaps(patch, band) {
  const { ink, upper } = columnInk(patch, band);
  const runs = [];
  let start = -1;
  let reaches = false;
  for (let x = 0; x <= patch.w; x += 1) {
    const has = x < patch.w && ink[x] > 0;
    if (has && start < 0) { start = x; reaches = false; }
    if (has && upper[x]) reaches = true;
    if (!has && start >= 0) {
      if (reaches) runs.push({ x0: start, x1: x });
      start = -1;
    }
  }
  return runs;
}

function bestDigit(vector, templates) {
  let digit = 0, score = -1;
  for (let d = 0; d < 10; d += 1) {
    const value = dot(vector, templates[d]);
    if (value > score) { score = value; digit = d; }
  }
  return { digit, score };
}

const PIECE_BASELINE = 0.5; // a piece must look more like a digit than this to pay off
const SKIP_COST = 1.1; // leaving an inked column unexplained costs up to this much
const WIDTH_BONUS = 10;
const PIECE_COST = 2.5; // every extra digit must earn its place, or a "6" is read as "16"

/**
 * Reads the number in a count box.
 *
 * Digits in small screenshots blur into each other, so the text is not cut
 * at gaps. Instead every way of cutting it into pieces is tried, each piece
 * is compared with the digit templates, and the best-looking cut wins.
 * Columns may be left out (gaps, the thousands dot), but skipping ink costs.
 *
 * @param digits contents of data/digits.json
 * @returns {{ value: number|null, confidence: number }} confidence is the weakest digit's score
 */
export function readCount(gray, width, box, digits) {
  const templates = digits.sets[sizeClass(box.h)];
  const patch = boxPatch(gray, width, box);
  const band = digitBand(patch);
  if (!band) return { value: null, confidence: 0 };
  const { ink, upper } = columnInk(patch, band);

  let first = 0;
  let last = patch.w - 1;
  while (first <= last && ink[first] === 0) first += 1;
  while (last >= first && ink[last] === 0) last -= 1;
  if (first > last) return { value: null, confidence: 0 };

  const minW = Math.round(PATCH_H * 0.11);
  const maxW = GLYPH_SPAN;
  const n = last - first + 1;
  const best = Array.from({ length: n + 1 }, () => ({ total: 0, pieces: [] }));
  for (let j = 1; j <= n; j += 1) {
    const skipped = first + j - 1;
    best[j] = { ...best[j - 1], total: best[j - 1].total - ink[skipped] * SKIP_COST };
    for (let w = minW; w <= Math.min(maxW, j); w += 1) {
      const x0 = first + j - w;
      // A piece starts and ends on ink: wider pieces score more, and empty
      // columns on the sides would otherwise turn a "1" into a "3".
      if (ink[x0] === 0 || ink[x0 + w - 1] === 0) continue;
      let reaches = false;
      for (let x = x0; x < x0 + w; x += 1) if (upper[x]) { reaches = true; break; }
      if (!reaches) continue;
      const { digit, score } = bestDigit(patchGlyph(patch, band, x0, x0 + w), templates);
      // Wider pieces explain more ink and count for more, but only mildly:
      // weighting by the plain width lets a wide wrong digit swallow its neighbour.
      const total = best[j - w].total + (score - PIECE_BASELINE) * (w + WIDTH_BONUS) * 0.5 - PIECE_COST;
      if (total > best[j].total)
        best[j] = { total, pieces: [...best[j - w].pieces, { digit, score, x0, x1: x0 + w }] };
    }
  }
  const { pieces } = best[n];
  if (pieces.length === 0 || pieces.length > 6) return { value: null, confidence: 0 };
  return {
    value: Number(pieces.map((piece) => piece.digit).join('')),
    confidence: Math.min(...pieces.map((piece) => piece.score)),
    pieces,
  };
}

// ---------- whole screenshot ----------

/** Looks for one count box of the known size around (cx, cy), trying many darkness levels. */
function findBoxNear(gray, width, height, grid, cx, cy) {
  const x0 = Math.max(0, Math.round(cx - grid.boxW * 0.85));
  const y0 = Math.max(0, Math.round(cy - grid.boxH * 1.1));
  const w = Math.min(width - x0, Math.round(grid.boxW * 1.7));
  const h = Math.min(height - y0, Math.round(grid.boxH * 2.2));
  if (w < grid.boxW || h < grid.boxH) return null;
  const crop = new Uint8Array(w * h);
  for (let y = 0; y < h; y += 1) crop.set(gray.subarray((y + y0) * width + x0, (y + y0) * width + x0 + w), y * w);
  let best = null;
  for (let level = 8; level <= 64; level += 3) {
    for (const box of findDarkBoxes({ width: w, height: h }, crop, level, h)) {
      // The bottom of the frame is its dimmest side, so a box may come out too tall.
      const okSize = Math.abs(box.w - grid.boxW) <= grid.boxW * 0.15 + 1 && box.h >= grid.boxH * 0.75 - 1 && box.h <= grid.boxH * 1.5 + 1;
      const bx = box.x + x0 + box.w / 2;
      const by = box.y + y0 + Math.min(box.h, grid.boxH) / 2;
      if (!okSize || Math.abs(bx - cx) > grid.boxW * 0.3 || Math.abs(by - cy) > grid.boxH * 0.6) continue;
      const misfit = Math.abs(box.w - grid.boxW) + Math.abs(box.h - grid.boxH);
      if (!best || misfit < best.misfit) best = { misfit, box: { x: box.x + x0, y: box.y + y0, w: box.w, h: box.h } };
    }
  }
  return best ? snapHeight(best.box, grid.boxH) : null;
}

/** Cuts a box that leaked through the dim bottom of its frame back to the common height. */
function snapHeight(box, boxH) {
  return box.h > boxH + 1 ? { ...box, h: boxH } : box;
}

const MAX_COLS = 4;
const ACCEPT_WITHOUT_BOX = 0.8; // portrait score needed when no count box was found

/**
 * Adds the tiles whose count box the global search missed: every free cell
 * next to a known one is checked for a box, or failing that for a portrait.
 */
function completeBlock(block, grid, image, gray, templates) {
  const key = (col, row) => `${col},${row}`;
  const known = new Map(block.cells.map((c) => [key(c.col, c.row), c]));
  const rejected = new Set();
  let grew = true;
  while (grew) {
    grew = false;
    const cols = [...known.values()].map((c) => c.col);
    const minCol = Math.min(...cols);
    const maxCol = Math.max(...cols);
    for (const cell of [...known.values()]) {
      for (const [dc, dr] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const col = cell.col + dc;
        const row = cell.row + dr;
        const k = key(col, row);
        if (known.has(k) || rejected.has(k)) continue;
        if (Math.max(maxCol, col) - Math.min(minCol, col) >= MAX_COLS) continue;
        const cx = block.x + col * grid.pitchX;
        const cy = block.y + row * grid.pitchY;
        let box = findBoxNear(gray, image.width, image.height, grid, cx, cy);
        let found = null;
        if (box) {
          found = { col, row, cx: box.x + box.w / 2, cy: box.y + box.h / 2, box };
        } else {
          const rect = tileRect(grid, cx, cy);
          const inside = rect.x >= 0 && rect.y >= 0 && rect.x + rect.w <= image.width && rect.y + rect.h <= image.height;
          const [top] = inside ? matchTile(image, rect, templates, true) : [];
          if (top && top.score >= ACCEPT_WITHOUT_BOX) {
            // Use the box position the layout predicts; its count may be unreadable.
            box = { x: Math.round(cx - grid.boxW / 2), y: Math.round(cy - grid.boxH / 2), w: grid.boxW, h: grid.boxH };
            found = { col, row, cx, cy, box, guessedBox: true };
          }
        }
        if (found) {
          known.set(k, found);
          grew = true;
        } else rejected.add(k);
      }
    }
  }
  const cells = [...known.values()];
  const minCol = Math.min(...cells.map((c) => c.col));
  const minRow = Math.min(...cells.map((c) => c.row));
  for (const c of cells) {
    c.col -= minCol;
    c.row -= minRow;
  }
  cells.sort((a, b) => a.row - b.row || a.col - b.col);
  return {
    cells,
    cols: Math.max(...cells.map((c) => c.col)) + 1,
    rows: Math.max(...cells.map((c) => c.row)) + 1,
    x: block.x + minCol * grid.pitchX,
    y: block.y + minRow * grid.pitchY,
  };
}

/** Enemy tiles have a red frame, your own do not. Returns how red the frame is. */
function frameRedness(image, rect) {
  let sum = 0, n = 0;
  const x0 = Math.round(rect.x), x1 = Math.round(rect.x + rect.w) - 1;
  const y0 = Math.round(rect.y), y1 = Math.round(rect.y + rect.h) - 1;
  const band = Math.max(1, Math.round(rect.w * 0.02));
  const add = (x, y) => {
    if (x < 0 || y < 0 || x >= image.width || y >= image.height) return;
    const i = (y * image.width + x) * 4;
    sum += image.data[i] - Math.max(image.data[i + 1], image.data[i + 2]);
    n += 1;
  };
  for (let b = 0; b < band; b += 1) {
    for (let x = x0; x <= x1; x += 1) { add(x, y0 + b); add(x, y1 - b); }
    for (let y = y0; y <= y1; y += 1) { add(x0 + b, y); add(x1 - b, y); }
  }
  return n ? sum / n : 0;
}

// A stack of a higher rank carries a pennant in the top left corner of its
// tile: a pale, cream-coloured chevron on a dark flag. The share of pixels of
// that colour in the corner is about 0.2 with a pennant and at most 0.02
// without, on every sample and at half to 1.6 times its size; the golden
// tile backgrounds are more saturated and do not count.
const PENNANT = { x0: 0.04, x1: 0.22, y0: 0.08, y1: 0.25, share: 0.08 };

/** Whether the tile in a rectangle shows the pennant of a higher rank. */
export function hasPennant(image, rect) {
  const xa = Math.max(0, Math.round(rect.x + rect.w * PENNANT.x0));
  const xb = Math.min(image.width, Math.round(rect.x + rect.w * PENNANT.x1));
  const ya = Math.max(0, Math.round(rect.y + rect.h * PENNANT.y0));
  const yb = Math.min(image.height, Math.round(rect.y + rect.h * PENNANT.y1));
  let pale = 0;
  for (let y = ya; y < yb; y += 1)
    for (let x = xa; x < xb; x += 1) {
      const i = (y * image.width + x) * 4;
      const r = image.data[i];
      const b = image.data[i + 2];
      if (r > 200 && image.data[i + 1] > 175 && b > 110 && r - b < 120) pale += 1;
    }
  const area = (xb - xa) * (yb - ya);
  return area > 0 && pale / area >= PENNANT.share;
}

const UNSURE_COUNT = { tiny: 0.85, small: 0.8, large: 0.7 }; // digit score below which a count is doubted
const NOT_A_TILE = 0.45; // a box that looks like a count box but has no known portrait above it
const UNSURE_PORTRAIT = 0.8; // below this score, or with a close runner-up, ask the user
const UNSURE_MARGIN = 0.08;

/**
 * Recognizes the armies in a screenshot.
 *
 * @param image {{width:number,height:number,data:Uint8ClampedArray}} RGBA pixels
 * @param templates portrait templates from makeTemplate (several per unit are fine)
 * @param digits contents of data/digits.json
 * @returns {{
 *   kind: 'none'|'grid'|'army',
 *   blocks: { role: 'grid'|'army'|'reserve'|'other', enemy: boolean, cols: number, rows: number, stacks: object[] }[]
 * }}
 * 'grid' is a single 8-slot grid (an enemy panel or a crop of your army);
 * 'army' is the army screen: your army on the left, reserve troops on the right.
 * A stack is { col, row, rect, unitId, score, alternatives, count, countConfidence, unsure }.
 */
export function recognize(image, templates, digits) {
  const { gray } = toGray(image);
  const grid = buildGrid(findCountBoxes(image, gray));
  if (!grid) return { kind: 'none', blocks: [] };

  const blocks = grid.blocks
    .map((block) => completeBlock(block, grid, image, gray, templates))
    .sort((a, b) => a.x - b.x || a.y - b.y)
    .map((block) => {
      const stacks = block.cells.map((cell) => {
        const ranked = matchTile(image, tileRect(grid, cell.cx, cell.cy), templates);
        // Several templates may belong to one unit: keep the best per unit.
        const perUnit = [];
        for (const c of ranked) if (!perUnit.some((p) => p.unitId === c.unitId)) perUnit.push(c);
        const [top, second] = perUnit;
        const read = readCount(gray, image.width, cell.box, digits);
        const countUnsure =
          read.value == null || cell.guessedBox || read.confidence < UNSURE_COUNT[sizeClass(cell.box.h)];
        return {
          col: cell.col,
          row: cell.row,
          rect: top.rect,
          unitId: top.unitId,
          ranked: hasPennant(image, top.rect),
          score: top.score,
          alternatives: perUnit.slice(1, 4).map((c) => ({ unitId: c.unitId, score: c.score })),
          count: read.value,
          countConfidence: read.confidence,
          box: cell.box,
          unsure: {
            unit: top.score < UNSURE_PORTRAIT || (second && top.score - second.score < UNSURE_MARGIN),
            count: countUnsure,
          },
        };
      });
      return { x: block.x, y: block.y, cols: block.cols, rows: block.rows, stacks: stacks.filter((s) => s.score >= NOT_A_TILE) };
    })
    .filter((block) => block.stacks.length > 0)
    .map((block) => ({ ...block, redness: median(block.stacks.map((s) => frameRedness(image, s.rect))) }));
  if (blocks.length === 0) return { kind: 'none', blocks: [] };

  // Blocks side by side mean the army screen: left column of blocks = armies, right = reserve.
  const left = blocks[0];
  const sideBySide = blocks.some((b) => b.x - left.x > grid.pitchX * (MAX_COLS - 0.5));
  for (const block of blocks) {
    if (!sideBySide) block.role = block === left ? 'grid' : 'other';
    else if (block.x - left.x > grid.pitchX * (MAX_COLS - 0.5)) block.role = 'reserve';
    else block.role = block === left ? 'army' : 'other'; // lower blocks on the left are commander armies
    block.enemy = block.role === 'grid' && block.redness > RED_FRAME;
  }
  return { kind: sideBySide ? 'army' : 'grid', blocks };
}

const RED_FRAME = 40;
