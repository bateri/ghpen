// Draws ghpen's icon, its mark (a pull request: two commits on a line and the branch that comes back
// to it), as PNGs, and writes them to src/assets/icon-<side>-<theme>.png. A terminal draws a program's
// icon only from the bytes it is given, so the program carries them (src/program/icons.rs names the
// files); run this again after changing the shapes here.
//
//   node tools/icon.mjs
//
// It uses nothing but Node: the shapes are strokes, filled with coverage taken from a grid of
// samples in each pixel, and the PNG is written by hand around zlib.

import { writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";

/** The mark in its 12-unit box, as the design draws it (mockup/variants/ghpen.js, `prShape`): every
 * part is a stroke of this width. */
const WIDTH = 1.3;
const NODES = [
  [3.4, 2.4],
  [3.4, 9.6],
  [8.6, 9.6],
];
const NODE_RADIUS = 1.25;
/** The lines: the one between the two commits, and the branch (its corner drawn in steps) with the
 * arrow at its end. */
function corner(from, via, to, steps = 8) {
  const out = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    out.push([
      (1 - t) * (1 - t) * from[0] + 2 * (1 - t) * t * via[0] + t * t * to[0],
      (1 - t) * (1 - t) * from[1] + 2 * (1 - t) * t * via[1] + t * t * to[1],
    ]);
  }
  return out;
}
const LINES = [
  [
    [3.4, 3.65],
    [3.4, 8.35],
  ],
  [[8.6, 8.35], [8.6, 5.2], ...corner([8.6, 5.2], [8.6, 3.6], [7, 3.6]), [5.8, 3.6]],
  [
    [6.9, 2.5],
    [5.8, 3.6],
    [6.9, 4.7],
  ],
];

/**
 * The part of that box an icon shows: all of it, the mark (x 1.5–10.5, y 0.5–11.5: the rings of the
 * commits reach above and below the rest) and its margin. A terminal draws the picture in the square
 * its own marks take, so the mark is as large beside them as it is in its box.
 */
const FRAME = { x: 0, y: 0, side: 12 };

/** One colour for each ground, as an icon's `theme` says: the ground the icon is made to stand on. */
const COLOURS = {
  dark: [0x3f, 0xb9, 0x50],
  light: [0x1a, 0x7f, 0x37],
};

/** 32 pixels is what a terminal's strip asks for on a Retina screen; 64 for those that draw larger. */
const SIDES = [32, 64];

const SAMPLES = 8;

/** How far the point is from the segment a-b. */
function segment(px, py, [ax, ay], [bx, by]) {
  const dx = bx - ax;
  const dy = by - ay;
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)));
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
}

/** Whether the point is on a ring of a commit. */
function onNode(px, py) {
  return NODES.some(([cx, cy]) => Math.abs(Math.hypot(px - cx, py - cy) - NODE_RADIUS) <= WIDTH / 2);
}

/** Whether the point is on a line of the mark. */
function onLine(px, py) {
  return LINES.some((points) => {
    for (let i = 0; i + 1 < points.length; i++) {
      if (segment(px, py, points[i], points[i + 1]) <= WIDTH / 2) return true;
    }
    return false;
  });
}

const SHAPES = [
  [onNode, 1],
  [onLine, 1],
];

function draw(side, [red, green, blue]) {
  const scale = FRAME.side / side;
  const rows = [];
  for (let row = 0; row < side; row++) {
    const line = Buffer.alloc(1 + side * 4); // a leading 0: no filter
    for (let column = 0; column < side; column++) {
      // The shapes are drawn one over another, each with its opacity.
      let alpha = 0;
      for (const [inside, opacity] of SHAPES) {
        let hits = 0;
        for (let sy = 0; sy < SAMPLES; sy++) {
          for (let sx = 0; sx < SAMPLES; sx++) {
            const px = FRAME.x + (column + (sx + 0.5) / SAMPLES) * scale;
            const py = FRAME.y + (row + (sy + 0.5) / SAMPLES) * scale;
            if (inside(px, py)) hits++;
          }
        }
        const cover = (hits / (SAMPLES * SAMPLES)) * opacity;
        alpha = cover + alpha * (1 - cover);
      }
      line.set([red, green, blue, Math.round(alpha * 255)], 1 + column * 4);
    }
    rows.push(line);
  }
  return png(side, Buffer.concat(rows));
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

function png(side, pixels) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(side, 0);
  header.writeUInt32BE(side, 4);
  header.set([8, 6, 0, 0, 0], 8); // 8 bits, RGBA, deflate, no filter method, no interlace
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(pixels, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

let written = 0;
for (const [theme, colour] of Object.entries(COLOURS)) {
  for (const side of SIDES) {
    writeFileSync(
      new URL(`../src/assets/icon-${side}-${theme}.png`, import.meta.url),
      draw(side, colour),
    );
    written++;
  }
}
console.log(`wrote ${written} icons to src/assets`);
