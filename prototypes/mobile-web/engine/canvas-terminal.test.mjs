import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { openCanvasTerminal } from "./canvas-terminal.mjs";
import { CHECKPOINT, OUTPUT, encodeRecord } from "./records.mjs";

const [wasmPath, checkpointPath] = process.argv.slice(2);
const draws = [];
const context = {
  fillRect(...rect) { draws.push(["rect", this.fillStyle, ...rect]); },
  strokeRect(...rect) { draws.push(["outline", ...rect]); },
  fillText(...glyph) { draws.push(["glyph", this.fillStyle, ...glyph]); },
};
const canvas = { width: 0, height: 0, getContext: () => context };
const mirror = await openCanvasTerminal(await readFile(wasmPath), canvas, {
  cellWidth: 8, cellHeight: 16, baseline: 12, font: "14px monospace",
});
try {
  assert.equal(mirror.accept(encodeRecord(CHECKPOINT, 1n, await readFile(checkpointPath))), "applied");
  assert.equal(mirror.paint(), 36);
  assert.deepEqual([canvas.width, canvas.height], [800, 576]);
  const wide = draws.find(draw => draw[0] === "glyph" && draw[2] === "你");
  const next = draws.find(draw => draw[0] === "glyph" && draw[2] === "好");
  assert.equal(next[3] - wide[3], 16);
  assert.equal(wide[1], "rgb(204,102,102)");
  assert.ok(draws.some(draw => draw[0] === "glyph" && draw[2].includes("🧑")));
  draws.length = 0;
  assert.equal(mirror.paint(), 0);
  assert.deepEqual(draws, []);
  const edit = new TextEncoder().encode("\u001b[8;1HChanged");
  assert.equal(mirror.accept(encodeRecord(OUTPUT, 2n, edit)), "applied");
  assert.equal(mirror.paint(), 2);
  assert.ok(draws.some(draw => draw[0] === "glyph" && draw[2] === "C" && draw[4] === 124));
  assert.equal(mirror.accept(encodeRecord(CHECKPOINT, 3n, await readFile(checkpointPath))), "applied");
  assert.equal(mirror.paint(), 36);
  console.log("Canvas adapter verified against native Ghostty checkpoint and WASM dirty rows");
} finally {
  mirror.dispose();
}
