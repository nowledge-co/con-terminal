import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { openCanvasTerminal } from "./canvas-terminal.mjs";
import { CHECKPOINT, OUTPUT, RESIZE, VIEWPORT_CHECKPOINT, encodeRecord } from "./records.mjs";

const [wasmPath, checkpointPath, viewportPath] = process.argv.slice(2);
const draws = [];
const context = {
  save() {}, restore() {}, beginPath() {}, rect() {}, clip() {},
  arc(...args) { draws.push(["arc", ...args]); }, stroke() {},
  drawImage(tile, ...args) { draws.push(["image", tile.pixels, ...args]); },
  setTransform(...transform) { draws.push(["transform", ...transform]); },
  fillRect(...rect) { draws.push(["rect", this.fillStyle, ...rect]); },
  strokeRect(...rect) { draws.push(["outline", ...rect]); },
  fillText(...glyph) { draws.push(["glyph", this.fillStyle, ...glyph]); },
};
const canvas = { width: 0, height: 0, style: {}, getContext: () => context };
canvas.ownerDocument = {
  createElement() {
    const tile = {};
    tile.getContext = () => ({
      createImageData: (w, h) => ({ data: new Uint8ClampedArray(w * h * 4) }),
      putImageData: rgba => { tile.pixels = Array.from(rgba.data); },
    });
    return tile;
  },
};
const { TerminalOutput } = await import("./terminal-output.mjs");
const wasm = await WebAssembly.compile(await readFile(wasmPath));
const snapshot = await readFile(checkpointPath);
let mirror;
let displayWidth, displayHeight;
const output = new TerminalOutput("810ac448-f356-40ec-a1ac-912dc0c89ce1", async () => {
  mirror = await openCanvasTerminal(wasm, canvas, {
    cellWidth: 8, cellHeight: 16, baseline: 12, pixelRatio: 2, font: "14px monospace",
    displayWidth: () => displayWidth, displayHeight: () => displayHeight,
  });
  return mirror;
});
const receive = (frame, sequence) => output.connect({
  fetchImpl: async (_, request) => {
    assert.equal(JSON.parse(request.body).resume?.sequence, sequence);
    return new Response(new ReadableStream({
      start(controller) {
        controller.enqueue(frame.subarray(0, 5));
        controller.enqueue(frame.subarray(5));
        controller.close();
      },
    }), {
      headers: {
        "content-type": "application/vnd.con.terminal-records.v1",
        "con-terminal-epoch": "0282066d-f111-4b31-8f22-6c148e1b7179",
      },
    });
  },
});
try {
  assert.equal(await receive(encodeRecord(CHECKPOINT, 1n, snapshot)), "disconnected");
  assert.equal(mirror.paint(), 36);
  assert.deepEqual([canvas.width, canvas.height], [1600, 1152]);
  assert.deepEqual(canvas.style, { width: "800px", height: "576px" });
  assert.deepEqual(draws[0], ["transform", 2, 0, 0, 2, 0, 0]);
  const wide = draws.find(draw => draw[0] === "glyph" && draw[2] === "你");
  const next = draws.find(draw => draw[0] === "glyph" && draw[2] === "好");
  assert.equal(next[3] - wide[3], 16);
  assert.equal(wide[1], "#cc6666");
  // The fixture leaves DEC 2027 off. Respect the individual cells Ghostty
  // gives us, even when their text would form a grapheme if concatenated.
  assert.ok(draws.some(draw => draw[0] === "glyph" && draw[2] === "🧑"));
  assert.ok(!draws.some(draw => draw[0] === "glyph" && draw[2] === "🧑🏽‍💻"));
  assert.match(mirror.visibleText(), /你好/);
  draws.length = 0;
  assert.equal(mirror.paint(), 0);
  assert.deepEqual(draws, []);
  displayHeight = 733;
  assert.equal(mirror.paint(), 36);
  assert.deepEqual(canvas.style, { width: "800px", height: "733px" });
  const bands = draws.filter(d => d[0] === "rect" && d[4] === 800);
  assert.equal(bands.length, 36);
  let bottom = 0;
  for (const [, , , y, , height] of bands) {
    assert.equal(y, bottom);
    bottom += height;
  }
  assert.equal(bottom, 733);
  assert.equal(mirror.paint(), 0);
  displayHeight = 1400;
  mirror.paint();
  assert.equal(canvas.style.height, "748px", "cap leading for short splits");
  displayHeight = 320;
  mirror.paint();
  assert.equal(canvas.style.height, "576px", "keyboard must not squash the grid");
  displayHeight = undefined;
  displayWidth = 1200;
  assert.equal(mirror.paint(), 36, "enlarging the display redraws the grid at a sharper scale");
  assert.deepEqual([canvas.width, canvas.height], [2400, 1728]);
  assert.deepEqual(canvas.style, { width: "800px", height: "576px" });
  assert.match(mirror.visibleText(), /你好/);
  displayWidth = 1136;
  draws.length = 0;
  assert.equal(mirror.paint(), 36);
  const scale = canvas.height / 576;
  const stripes = draws.filter(d => d[0] === "rect" && d[4] === 800);
  assert.equal(stripes.length, 36);
  for (const [, , , y, , h] of stripes) {
    for (const edge of [y, y + h]) {
      assert.ok(Math.abs(edge * scale - Math.round(edge * scale)) < 1e-6);
    }
  }
  displayWidth = undefined;
  assert.equal(mirror.paint(), 36);
  assert.deepEqual([canvas.width, canvas.height], [1600, 1152]);
  const hostBackground = mirror.background;
  const hostTheme = mirror.hostTheme();
  assert.equal(hostTheme.background, Number.parseInt(hostBackground.slice(1), 16));
  assert.equal(hostTheme.ansi.length, 16);
  for (const [theme, bg, red] of [
    ["light", "#faf9f5", "#e05a52"], ["dark", "#100f0f", "#d14d41"], [undefined, hostBackground, "#cc6666"],
  ]) {
    draws.length = 0;
    assert.equal(mirror.paint(theme), 36);
    assert.equal(mirror.background, bg);
    assert.deepEqual(mirror.hostTheme(), hostTheme, "the desktop preview retains host colors under an override");
    assert.ok(draws.some(draw => draw[0] === "glyph" && draw[1] === red && draw[2] === "你"));
    assert.equal(mirror.paint(theme), 0);
  }
  const edit = new TextEncoder().encode("\u001b[8;1HChanged");
  assert.equal(await receive(encodeRecord(OUTPUT, 2n, edit), "1"), "disconnected");
  assert.equal(mirror.paint(), 2);
  assert.ok(draws.some(draw => draw[0] === "glyph" && draw[2] === "C" && draw[4] === 124));
  assert.equal(await receive(encodeRecord(CHECKPOINT, 3n, snapshot), "2"), "disconnected");
  assert.equal(mirror.paint(), 36);
  draws.length = 0;
  const graphemeMode = new TextEncoder().encode("\u001b[?2027h\u001b[8;1H🧑🏽‍💻X");
  assert.equal(await receive(encodeRecord(OUTPUT, 4n, graphemeMode), "3"), "disconnected");
  mirror.paint();
  const grapheme = draws.find(draw => draw[0] === "glyph" && draw[2] === "🧑🏽‍💻");
  const adjacent = draws.find(draw => draw[0] === "glyph" && draw[2] === "X");
  assert.ok(grapheme, "Ghostty's whole cluster is sent to Canvas in one draw");
  assert.equal(adjacent[3] - grapheme[3], 16, "the adjacent cell keeps its native column");
  assert.match(mirror.visibleText(), /🧑🏽‍💻X/);
  canvas.getBoundingClientRect = () => ({ left: 10, top: 20, width: 400, height: 288 });
  const emoji = mirror.selectionAt(15, 20 + 7 * 8 + 1);
  assert.equal(emoji.text.slice(emoji.hit.start, emoji.hit.end), "🧑🏽‍💻");
  const maskedAndWrapped = new TextEncoder().encode(
    "\x1b[2J\x1b[H  你\x1b[8mhidden界\x1b[28mX\r\n" +
    "a".repeat(99) + "好Z",
  );
  assert.equal(await receive(encodeRecord(OUTPUT, 5n, maskedAndWrapped), "4"), "disconnected");
  assert.match(mirror.visibleText(), /🧑🏽‍💻X/, "selection reads the last painted frame");
  mirror.paint();
  const wordAt = (x, y) => {
    const { text, hit } = mirror.selectionAt(10 + x * 4 + 1, 20 + y * 8 + 1);
    return hit && text.slice(hit.start, hit.end);
  };
  assert.equal(wordAt(3, 0), "你", "second cell of a wide glyph");
  assert.equal(wordAt(5, 0), undefined, "hidden text stays hidden");
  assert.equal(wordAt(2, 2), "Z", "soft-wrapped rows keep logical offsets");
  assert.equal(mirror.selectionAt(9, 20), null);
  const selected = mirror.visibleText();
  assert.equal(selected, "  你        X\n" + "a".repeat(99) + "好Z");
  assert.equal(mirror.paint(), 0, "selection does not invalidate or consume dirty rows");
  const history = new TextEncoder().encode("\x1b[?1049l\x1b[2J\x1b[H" +
    Array.from({ length: 75 }, (_, row) => `history ${row}`).join("\r\n"));
  assert.equal(await receive(encodeRecord(OUTPUT, 6n, history), "5"), "disconnected");
  mirror.paint();
  const tail = mirror.viewport();
  assert.equal(tail.offset, tail.total - tail.rows);
  assert.match(mirror.visibleText(), /history 74/);
  mirror.scrollToRow(0);
  mirror.paint();
  assert.equal(mirror.viewport().offset, 0);
  assert.match(mirror.visibleText(), /history 0/);
  assert.equal(wordAt(2, 0), "history", "scrollback is selectable without mouse reporting");
  assert.doesNotMatch(mirror.visibleText(), /history 74/);
  mirror.scrollToRow();
  mirror.paint();
  assert.deepEqual(mirror.viewport(), tail);
  assert.match(mirror.visibleText(), /history 74/);
  if (viewportPath) {
    const prefix = await readFile(viewportPath);
    assert.equal(await receive(encodeRecord(VIEWPORT_CHECKPOINT, 7n, prefix), "6"), "disconnected");
    const continuation = new TextEncoder().encode("1mContinued");
    assert.equal(await receive(encodeRecord(OUTPUT, 8n, continuation), "7"), "disconnected");
    draws.length = 0;
    mirror.paint();
    assert.match(mirror.visibleText(), /Live prefix\nContinued/);
    assert.ok(draws.some(draw => draw[0] === "glyph" && draw[1] === "#cc6666" && draw[2] === "C"));
  }
  // The phone anchors its short viewport to the painted cursor. A hidden
  // native cursor must not act as a scroll target.
  const last = viewportPath ? 8n : 6n;
  assert.equal(await receive(encodeRecord(OUTPUT, last + 1n, Buffer.from("\x1b[?25h\x1b[?1000h\x1b[30;1H\x1b[2K\x1b[30;60H[Help]\x1b[30;1H")),
    String(last)), "disconnected");
  mirror.paint();
  assert.equal(mirror.cursorRow, 29);
  canvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: 400, height: 360 });
  assert.ok(mirror.mouseTracking);
  assert.equal(mirror.isInputPoint(160, 295), false, "retain precise mouse routing");
  assert.ok(mirror.isInputPoint(160, 295, true), "touch in an empty prompt");
  assert.equal(mirror.isInputPoint(240, 295, true), false, "same-row TUI action");
  assert.equal(mirror.isInputPoint(160, 285, true), false, "adjacent row");
  assert.equal(await receive(encodeRecord(OUTPUT, last + 2n, Buffer.from("\x1b[?25l")),
    String(last + 1n)), "disconnected");
  mirror.paint();
  assert.equal(mirror.cursorRow, null);
  assert.equal(mirror.inputAnchor(), null);
  const themed = new TextEncoder().encode(
    "\x1b]10;#100f0f\x07\x1b]11;#fffcf0\x07\x1b]12;#205ea6\x07" +
    "\x1b]4;1;#af3029\x07\x1b[?25h\x1b[2 q\x1b[1;1H\x1b[31mZ\x1b[0m",
  );
  assert.equal(await receive(encodeRecord(OUTPUT, last + 3n, themed),
    String(last + 2n)), "disconnected");
  draws.length = 0;
  mirror.paint();
  assert.deepEqual(mirror.inputAnchor(), { x: 4, y: 0, rowHeight: 10, ink: "#100f0f" },
    "preedit uses the scaled grid and live terminal foreground");
  assert.equal(mirror.background, "#fffcf0");
  assert.ok(draws.some(draw => draw[0] === "glyph" && draw[1] === "#af3029" && draw[2] === "Z"));
  assert.ok(draws.some(draw => draw[0] === "rect" && draw[1] === "#205ea6"));
  mirror.setFont('13.333px "OpenMono Nerd"');
  assert.equal(mirror.paint(), 36, "a late-loading face repaints existing output");
  // Exercise the actual packaged parser. Unicode placements are encoded
  // as private-use characters with image IDs in the color attributes.
  assert.deepEqual(WebAssembly.Module.imports(wasm), []);
  let sequence = last + 3n;
  const write = text => {
    draws.length = 0;
    mirror.accept(encodeRecord(OUTPUT, ++sequence, Buffer.from(text)));
    mirror.paint();
  };
  const size = new DataView(new ArrayBuffer(12));
  size.setUint16(0, 100);
  size.setUint16(2, 36);
  size.setUint32(4, 8);
  size.setUint32(8, 16);
  mirror.accept(encodeRecord(RESIZE, ++sequence, new Uint8Array(size.buffer)));
  write("\x1b[2;3H\x1b_Ga=T,f=24,i=7,s=1,v=1,c=3,r=2,q=2;/wAA\x1b\\");
  const red = draws.find(d => d[0] === "image");
  assert.deepEqual(red.slice(1), [[255, 0, 0, 255], 0, 0, 1, 1, 16, 16, 24, 32]);
  draws.length = 0;
  assert.equal(mirror.paint(), 0);
  assert.deepEqual(draws, []);
  write("\x1b[9;1H"); // Moving the cursor dirties its old row too.
  write("typing");
  assert.ok(draws.some(d => d[0] === "glyph"));
  assert.ok(!draws.some(d => d[0] === "image"), "typing elsewhere leaves the image intact");
  write("\x1b_Ga=T,t=d,f=24,i=1,p=1,s=1,v=2,U=1,c=2,r=1,q=2;////////\x1b\\" +
    "\x1b[2;20H\x1b[38;5;1;58;5;1m\u{10EEEE}\u{10EEEE}\x1b[0m");
  assert.ok(draws.some(d => d[0] === "image" && d[1].length === 8));
  assert.ok(!mirror.visibleText().includes("\u{10EEEE}"));
  write("\x1b_Ga=d,d=I,i=7,q=2\x1b\\");
  assert.ok(!draws.some(d => d[0] === "image" && d[1].length === 4));
  assert.ok(draws.some(d => d[0] === "rect"));
  displayWidth = 1137;
  displayHeight = 731;
  write("\x1b[?25l\x1b[2J\x1b[H\x1b[38;2;19;34;51m███▌\r\n▄▀▁▔▐▕\x1b[0mA");
  const bars = draws.filter(d => d[0] === "rect" && d[1] === "#132233");
  assert.equal(bars.length, 10);
  const px = (v, scale) => Math.round(v * scale);
  const bounds = bars.map(([, , x, y, w, h]) => [
    px(x, canvas.width / 800), px(y, canvas.height / 731),
    px(x + w, canvas.width / 800), px(y + h, canvas.height / 731),
  ]);
  for (let i = 0; i < 3; ++i) {
    assert.equal(bounds[i][2], bounds[i + 1][0]);
    assert.equal(bounds[i][3], bounds[5][1]);
  }
  assert.equal(bounds[4][1], bounds[5][3]);
  assert.ok(bounds[6][1] > bounds[4][1]);
  assert.ok(bounds[9][2] - bounds[9][0] < bounds[8][2] - bounds[8][0]);
  assert.ok(draws.some(d => d[0] === "glyph" && d[2] === "A"));
  assert.ok(mirror.visibleText().includes("███▌"));
  // Rasterize the straight segments at backing resolution. A single
  // background pixel between rows is visible on a stretched phone grid.
  for (const [w, h] of [[800, 576], [1137, 731], [1231, 749]]) {
    displayWidth = w;
    displayHeight = h;
    write("\x1b[2J\x1b[H\x1b[38;2;19;34;51m╭─┬─╮┃║│\r\n│ │ │┃║│\r\n╰─┴─╯┃║│┆|A");
    assert.equal(draws.filter(d => d[0] === "arc").length, 4);
    for (const literal of "┆|A") assert.ok(draws.some(d => d[0] === "glyph" && d[2] === literal));
    assert.ok(mirror.visibleText().includes("│ │ │┃║│"));
    const height = Math.round(canvas.height * 3 / 36);
    const rows = Array.from({ length: height }, () => new Set());
    function paintLines(color) {
      for (const [kind, ink, x, y, width, height] of draws) {
        if (kind !== "rect" || ink !== color) continue;
        const a = px(y, canvas.height / h), b = px(y + height, canvas.height / h);
        for (let r = a; r < b; r++) {
          for (let col = px(x, canvas.width / 800); col < px(x + width, canvas.width / 800); col++) {
            rows[r].add(col);
          }
        }
      }
    }
    paintLines("#132233");
    const middle = rows[Math.floor(height / 2)];
    // Columns 5–7 contain a heavy stroke, two rails and a thin stroke.
    const anchors = [...middle].filter(col => col >= 5 * canvas.width / 100);
    assert.equal(anchors.filter(col => !middle.has(col - 1)).length, 4);
    const continuous = () => rows.every(row => anchors.every(col => row.has(col)));
    assert.ok(continuous());
    for (const row of rows.slice(Math.round(canvas.height / 36), Math.round(canvas.height / 18))) row.clear();
    write("\x1b[2;1H\x1b[38;2;68;85;102m│ │ │┃║│");
    paintLines("#445566");
    assert.ok(continuous(), "repainting the middle row preserves both joins");

    // A single rail crossing a double line runs through the gap. Two
    // double lines turn at the intersection, leaving the center open.
    write("\x1b[2J\x1b[H\x1b[38;2;19;34;51m│ ║ ║\r\n╪─╫─╬\r\n│ ║ ║");
    for (const row of rows) row.clear();
    paintLines("#132233");
    const center = col => Math.floor((px(col, canvas.width / 100) +
      px(col + 1, canvas.width / 100)) / 2);
    const midRow = Math.floor((px(1, canvas.height / 36) + px(2, canvas.height / 36)) / 2);
    assert.ok(rows.every(row => row.has(center(0))), "╪ keeps its vertical stroke");
    for (let x = center(1); x <= center(3); x++) {
      assert.ok(rows[midRow].has(x), "╫ keeps its horizontal stroke");
    }
    assert.ok(!rows[midRow].has(center(4)), "╬ keeps its central gap");

    // Replace only the dividing row, as a TUI does when a table changes.
    write("\x1b[2J\x1b[H\x1b[38;2;19;34;51m│   │   │\r\n│   │   │\r\n│   │   │");
    for (const row of rows) row.clear();
    paintLines("#132233");
    const top = px(1, canvas.height / 36), bottom = px(2, canvas.height / 36);
    const rails = [...rows[0]];
    assert.ok(rails.length >= 3);
    for (const divider of ["├───┼───┤", "┝━━━┿━━━┥", "╞═══╪═══╡", "│   │   │"]) {
      for (const row of rows.slice(top, bottom)) row.clear();
      write("\x1b[2;1H\x1b[38;2;68;85;102m" + divider);
      paintLines("#445566");
      assert.ok(rows.every(row => rails.every(x => row.has(x))),
        divider + " must preserve every pixel of all three vertical rules");
      if (divider.startsWith("│")) continue;
      const bars = rows.slice(top, bottom).filter(row => row.has(center(2)));
      assert.ok(bars.length > 0);
      for (const bar of bars) {
        for (let x = center(0); x <= center(8); x++) assert.ok(bar.has(x), divider);
      }
    }
  }
  console.log("Canvas adapter verified against native Ghostty checkpoint and WASM dirty rows");
} finally {
  mirror?.dispose();
}
