import { SurfaceStream } from "./records.mjs";

// First sixteen ANSI entries match con-terminal's built-in terminal themes.
export const defaultTerminalThemes = {
  light: {
    foreground: 0x141413, background: 0xfaf9f5,
    ansi: [0x3d3d3a, 0xe05a52, 0x139352, 0xa37200, 0x356ad1, 0x8741bb, 0x0e7e83, 0x595953,
      0x858580, 0xe05a52, 0x139352, 0xa37200, 0x356ad1, 0x8741bb, 0x0e7e83, 0xfaf9f5],
  },
  dark: {
    foreground: 0xcecdc3, background: 0x100f0f,
    ansi: [0x100f0f, 0xd14d41, 0x879a39, 0xd0a215, 0x4385be, 0x8b7ec8, 0x3aa99f, 0xcecdc3,
      0x575653, 0xd14d41, 0x879a39, 0xd0a215, 0x4385be, 0xce5d97, 0x3aa99f, 0xcecdc3],
  },
};

// Solid Unicode box drawing arms, ordered left, right, up, down.
// Dashed lines and diagonals deliberately retain their font outlines.
const boxArms = new Map();
function registerArms(direction, light, heavy, double) {
  for (const [weight, chars] of [light, heavy, double].entries()) {
    for (const ch of chars) {
      if (!boxArms.has(ch)) boxArms.set(ch, [0, 0, 0, 0]);
      boxArms.get(ch)[direction] = weight + 1;
    }
  }
}
registerArms(0, "─┐┒┘┚┤┦┧┨┬┮┰┲┴┶┸┺┼┾╀╁╂╄╆╊╖╜╢╥╨╫╮╯╴╼", "━┑┓┙┛┥┩┪┫┭┯┱┳┵┷┹┻┽┿╃╅╇╈╉╋╸╾", "═╕╗╛╝╡╣╤╦╧╩╪╬");
registerArms(1, "─┌┎└┖├┞┟┠┬┭┰┱┴┵┸┹┼┽╀╁╂╃╅╉╓╙╟╥╨╫╭╰╶╾", "━┍┏┕┗┝┡┢┣┮┯┲┳┶┷┺┻┾┿╄╆╇╈╊╋╺╼", "═╒╔╘╚╞╠╤╦╧╩╪╬");
registerArms(2, "│└┕┘┙├┝┟┢┤┥┧┪┴┵┶┷┼┽┾┿╁╅╆╈╘╛╞╡╧╪╯╰╵╽", "┃┖┗┚┛┞┠┡┣┦┨┩┫┸┹┺┻╀╂╃╄╇╉╊╋╹╿", "║╙╚╜╝╟╠╢╣╨╩╫╬");
registerArms(3, "│┌┍┐┑├┝┞┡┤┥┦┩┬┭┮┯┼┽┾┿╀╃╄╇╒╕╞╡╤╪╭╮╷╿", "┃┎┏┒┓┟┠┢┣┧┨┪┫┰┱┲┳╁╂╅╆╈╉╊╋╻╽", "║╓╔╖╗╟╠╢╣╥╦╫╬");

function drawBox(ctx, ch, [left, right, up, down], x0, y0, x1, y1, sx, sy, pen) {
  // Integer backing pixels make adjoining cells meet across dirty-row paints.
  const x = Math.round((x0 + x1 - pen) / 2);
  const y = Math.round((y0 + y1 - pen) / 2);
  const rect = (l, t, r, b) => ctx.fillRect(l / sx, t / sy, (r - l) / sx, (b - t) / sy);
  if (ch === "│") return rect(x, y0, x + pen, y1);
  if (ch === "─") return rect(x0, y, x1, y + pen);
  const corner = "╰╭╮╯".indexOf(ch);
  if (corner >= 0 && Math.min(x1 - x0, y1 - y0) >= pen + 2) {
    const radius = Math.floor((Math.min(x1 - x0, y1 - y0) - pen) / 2);
    const cx = x + pen / 2 + (right ? radius : -radius);
    const cy = y + pen / 2 + (down ? radius : -radius);
    const angle = (corner + 1) * Math.PI / 2;
    ctx.strokeStyle = ctx.fillStyle;
    ctx.lineWidth = pen / sx;
    ctx.beginPath();
    ctx.arc(cx / sx, cy / sy, radius / sx, angle, angle + Math.PI / 2);
    ctx.stroke();
    rect(x, up ? y0 : Math.floor(cy), x + pen, up ? Math.ceil(cy) : y1);
    rect(right ? Math.floor(cx) : x0, y, right ? x1 : Math.ceil(cx), y + pen);
    return;
  }
  // Draw both axes with the same joining rules. At double junctions each
  // rail turns independently, leaving the central channel clear.
  function axis(vertical, before, after, near, far) {
    const mid = vertical ? y : x;
    const cross = vertical ? x : y;
    const lo = vertical ? y0 : x0;
    const hi = vertical ? y1 : x1;
    // Give a through stroke the same uninterrupted span as │ or ─.
    // Only split rails that turn, change weight, or end at the junction.
    if (before === after && (before === 1 || before === 2)) {
      const size = before * pen;
      const c = cross - Math.floor((size - pen) / 2);
      if (vertical) rect(c, lo, c + size, hi);
      else rect(lo, c, hi, c + size);
      return;
    }
    for (let side = -1; side <= 1; side += 2) {
      const weight = side < 0 ? before : after;
      if (!weight) continue;
      const size = weight === 2 ? pen * 2 : pen;
      const gap = weight === 3 ? pen : 0;
      for (let offset = -gap; offset <= gap; offset += 2 * pen) {
        const across = offset ? (offset < 0 ? near : far) : near || far;
        let end = mid + (side < 0 ? pen : 0);
        if (across === 3) end += side * pen;
        else if (!across && !(before && after) && (near || far) === 3) end -= side * pen;
        else if (across === 2) end -= side * Math.floor(pen / 2);
        const a = side < 0 ? lo : end;
        const b = side < 0 ? end : hi;
        const c = cross + offset - Math.floor((size - pen) / 2);
        if (vertical) rect(c, a, c + size, b);
        else rect(a, c, b, c + size);
      }
    }
  }
  axis(false, left, right, up, down);
  axis(true, up, down, left, right);
}

// The host supplies VT state and dimensions. CSS can scale this canvas to fit
// the available screen without changing the terminal's character grid.
export async function openCanvasTerminal(module, canvas, metrics) {
  const context = canvas.getContext("2d", { alpha: false });
  if (!context) throw new Error("Canvas 2D is unavailable");
  const { cellWidth, cellHeight, baseline, font } = metrics;
  if (![cellWidth, cellHeight, baseline].every(Number.isFinite) ||
      cellWidth < 1 || cellHeight < 1 || baseline < 0 || baseline > cellHeight) {
    throw new RangeError("Invalid terminal font metrics");
  }
  const instance = await WebAssembly.instantiate(module);
  const api = instance.exports;
  api.con_init_images?.();
  const decoder = new TextDecoder();
  let memoryView = new DataView(api.memory.buffer);
  const view = () => {
    const memory = api.memory.buffer;
    if (memoryView.buffer !== memory) memoryView = new DataView(memory);
    return memoryView;
  };
  const bytes = (ptr, len) => new Uint8Array(api.memory.buffer, ptr, len);
  const start = api.ghostty_type_json();
  const json = bytes(start, api.memory.buffer.byteLength - start);
  const { types } = JSON.parse(decoder.decode(json.subarray(0, json.indexOf(0))));
  const results = types.GhosttyResult.values;
  const render = types.GhosttyRenderStateData.values;
  const terminalData = types.GhosttyTerminalData.values;
  const rowKinds = types.GhosttyRenderStateRowData.values;
  const cellKinds = types.GhosttyRenderStateRowCellsData.values;
  const colorLayout = types.GhosttyRenderStateColors;
  const textLayout = types.GhosttyBuffer;
  const styleLayout = types.GhosttyStyle;
  const cursorLayout = types.GhosttyRenderStateCursor;
  const scrollbarLayout = types.GhosttyTerminalScrollbar;
  const scrollLayout = types.GhosttyTerminalScrollViewport;
  const scrollTags = types.GhosttyTerminalScrollViewportTag.values;
  const check = (rc) => {
    if (rc !== results.SUCCESS) throw new Error(`Ghostty operation failed (${rc})`);
  };
  const alloc = (size) => {
    const ptr = api.ghostty_wasm_alloc(size);
    if (!ptr) throw new Error("Ghostty allocation failed");
    return ptr;
  };
  const withBytes = (source, operation) => {
    const ptr = alloc(source.byteLength);
    try {
      bytes(ptr, source.byteLength).set(source);
      return operation(ptr, source.byteLength);
    } finally {
      api.ghostty_wasm_free(ptr, source.byteLength);
    }
  };
  const receive = (create) => {
    const ptr = api.ghostty_wasm_alloc_opaque();
    if (!ptr) throw new Error("Ghostty handle allocation failed");
    try {
      check(create(ptr));
      const handle = api.ghostty_wasm_take_opaque(ptr);
      if (!handle) throw new Error("Ghostty returned an empty handle");
      return handle;
    } finally {
      api.ghostty_wasm_free_opaque(ptr);
    }
  };

  let terminal = 0;
  let disposed = false;
  let state = 0;
  let fullPaint = true;
  let background;
  let hitGrid;
  let cursorRow = null;
  let cursorColumn = null;
  let paintedGrid;
  let promptEnd = 0;
  const iterator = receive(out => api.ghostty_render_state_row_iterator_new(0, out));
  const cells = receive(out => api.ghostty_render_state_row_cells_new(0, out));
  const scratchSize = Math.max(
    colorLayout.size, styleLayout.size, textLayout.size, cursorLayout.size,
    scrollbarLayout.size, scrollLayout.size,
  );
  const scratch = alloc(scratchSize);
  const textSize = 1024;
  const text = alloc(textSize);
  const rgb = ptr => {
    const memory = view();
    return (memory.getUint8(ptr) << 16) | (memory.getUint8(ptr + 1) << 8) | memory.getUint8(ptr + 2);
  };
  const cssColor = color => `#${color.toString(16).padStart(6, "0")}`;
  const uint16 = (field) => {
    check(api.ghostty_render_state_get(state, field, scratch));
    return view().getUint16(scratch, true);
  };

  let fonts;
  function setFont(face) {
    fonts = [face, `bold ${face}`, `italic ${face}`, `italic bold ${face}`];
    fullPaint = true;
  }
  setFont(font);
  const flags = types.GhosttyStyleFlags.bits;
  const hasFlag = (style, name) => (style & (1 << flags[name].lsb)) !== 0;
  const rawLayout = types.GhosttyCellsView.fields;
  const cellLayout = types.GhosttyCell;
  const contentTag = cellLayout.bits.content_tag;
  const tagMask = (1 << contentTag.width) - 1;
  const content = cellLayout.bits.content;
  const codepoint = content.arms.CODEPOINT.bits.codepoint;
  // The exported packed cell puts the content and tag in its low word.
  const codepointShift = content.lsb + codepoint.lsb;
  const codepointMask = (1 << codepoint.width) - 1;
  const contentTags = types.GhosttyCellContentTag.values;
  const tag = low => (low >>> contentTag.lsb) & tagMask;
  const wide = cellLayout.bits.wide;
  const { WIDE, SPACER_HEAD, SPACER_TAIL } = types.GhosttyCellWide.values;
  const wideShift = BigInt(wide.lsb);
  const wideMask = (1n << BigInt(wide.width)) - 1n;
  function rowCells() {
    view().setUint32(scratch, cells, true);
    check(api.ghostty_render_state_row_get(iterator, rowKinds.CELLS, scratch));
    check(api.ghostty_render_state_row_get(iterator, rowKinds.CELLS_RAW, scratch));
    return {
      ptr: view().getUint32(scratch + rawLayout.ptr.offset, true),
      count: view().getUint32(scratch + rawLayout.len.offset, true),
    };
  }
  function cellStyle(col) {
    check(api.ghostty_render_state_row_cells_select(cells, col));
    check(api.ghostty_render_state_row_cells_get(cells, cellKinds.STYLE, scratch));
    return view().getUint16(scratch + styleLayout.fields.flags.offset, true);
  }
  function cellText(low, kind) {
    // Ghostty already exports the packed scalar in the row. Reserve the
    // UTF-8 round trip for cells containing an actual grapheme cluster.
    if (kind === contentTags.CODEPOINT) {
      const scalar = (low >>> codepointShift) & codepointMask;
      return scalar && scalar !== 0x10eeee ? String.fromCodePoint(scalar) : "";
    }
    if (kind !== contentTags.CODEPOINT_GRAPHEME) return "";
    view().setUint32(scratch + textLayout.fields.ptr.offset, text, true);
    view().setUint32(scratch + textLayout.fields.cap.offset, textSize, true);
    const rc = api.ghostty_render_state_row_cells_get(cells, cellKinds.GRAPHEMES_UTF8, scratch);
    if (rc === results.OUT_OF_SPACE) return "";
    check(rc);
    const len = view().getUint32(scratch + textLayout.fields.len.offset, true);
    const value = decoder.decode(bytes(text, len));
    return value.codePointAt(0) === 0x10eeee ? "" : value;
  }

  // Ghostty resolves fixed, relative and Unicode placements. Cache only the
  // visible pixel generations, never raw pointers into growable WASM memory.
  const placements = api.con_init_images
    ? receive(out => api.ghostty_render_state_image_iterator_new(0, out)) : 0;
  const layers = types.GhosttyImageLayer.values;
  let generation, sprites = new Map(), pictures = [];
  function resetPictures() {
    generation = undefined;
    pictures = [];
    sprites.clear();
  }
  function sprite(graphics, id, budget) {
    const image = api.ghostty_kitty_graphics_image(graphics, id);
    if (!image) return;
    const fields = types.GhosttyKittyGraphicsImageData.values;
    const get = field => {
      check(api.ghostty_kitty_graphics_image_get(image, field, scratch));
      return view().getUint32(scratch, true);
    };
    const w = get(fields.WIDTH), h = get(fields.HEIGHT);
    const format = get(fields.FORMAT), formats = types.GhosttyKittyImageFormat.values;
    const channels = format === formats.RGBA ? 4 : format === formats.RGB ? 3
      : format === formats.GRAY_ALPHA ? 2 : format === formats.GRAY ? 1 : 0;
    if (!channels || !w || !h || w > 8192 || h > 8192 || w * h > budget) return;
    if (api.ghostty_kitty_graphics_image_get(image, fields.PIXELS, scratch) !== results.SUCCESS) return;
    const { ptr, len } = types.GhosttyString.fields;
    if (view().getUint32(scratch + len.offset, true) !== w * h * channels) return;
    const src = bytes(view().getUint32(scratch + ptr.offset, true), w * h * channels);
    const tile = canvas.ownerDocument.createElement("canvas");
    tile.width = w;
    tile.height = h;
    const ctx = tile.getContext("2d");
    if (!ctx) return;
    const rgba = ctx.createImageData(w, h);
    if (channels === 4) rgba.data.set(src);
    else for (let i = 0, j = 0; i < src.length; i += channels, j += 4) {
      rgba.data[j] = src[i];
      rgba.data[j + 1] = channels === 3 ? src[i + 1] : src[i];
      rgba.data[j + 2] = channels === 3 ? src[i + 2] : src[i];
      rgba.data[j + 3] = channels === 2 ? src[i + 1] : 255;
    }
    ctx.putImageData(rgba, 0, 0);
    return tile;
  }

  function updatePictures(cols, rows) {
    if (!placements) return;
    check(api.ghostty_render_state_get(state, render.IMAGE_PLACEMENTS_GENERATION, scratch));
    const next = view().getBigUint64(scratch, true);
    if (generation === next && !fullPaint) return;
    generation = next;
    if (pictures.length) fullPaint = true;
    pictures = [];
    view().setUint32(scratch, placements, true);
    check(api.ghostty_render_state_get(state, render.IMAGE_ITERATOR, scratch));
    if (!api.ghostty_render_state_image_iterator_next(placements)) {
      sprites.clear();
      return;
    }
    const read = field => {
      check(api.ghostty_terminal_get(terminal, field, scratch));
      return view().getUint32(scratch, true);
    };
    const graphics = read(terminalData.KITTY_GRAPHICS);
    const cw = read(terminalData.WIDTH_PX) / cols, ch = read(terminalData.HEIGHT_PX) / rows;
    if (!graphics || !cw || !ch) return;
    const visible = new Map();
    const f = types.GhosttyRenderStateImageData.values;
    const get = field => {
      check(api.ghostty_render_state_image_get(placements, field, scratch));
      if (field === f.IMAGE_GENERATION) return view().getBigUint64(scratch, true);
      return field === f.VIEWPORT_COL || field === f.VIEWPORT_ROW
        ? view().getInt32(scratch, true) : view().getUint32(scratch, true);
    };
    let budget = 2_500_000, count = 0;
    do {
      if (++count > 4096) break;
      const id = get(f.IMAGE_ID);
      const key = id + ":" + get(f.IMAGE_GENERATION);
      if (!visible.has(key)) {
        const tile = sprites.get(key) ?? sprite(graphics, id, budget);
        if (tile && tile.width * tile.height <= budget) {
          budget -= tile.width * tile.height;
          visible.set(key, tile);
        } else visible.set(key, null);
      }
      const tile = visible.get(key);
      if (!tile) continue;
      pictures.push({
        layer: get(f.LAYER), tile,
        source: [get(f.SOURCE_X), get(f.SOURCE_Y), get(f.SOURCE_WIDTH), get(f.SOURCE_HEIGHT)],
        x: get(f.VIEWPORT_COL) + get(f.CELL_OFFSET_X) / cw,
        y: get(f.VIEWPORT_ROW) + get(f.CELL_OFFSET_Y) / ch,
        w: get(f.PIXEL_WIDTH) / cw, h: get(f.PIXEL_HEIGHT) / ch,
      });
    } while (api.ghostty_render_state_image_iterator_next(placements));
    sprites = visible;
    if (pictures.length) fullPaint = true;
  }

  const stream = new SurfaceStream(
    (payload, viewportOnly) => {
      const next = withBytes(payload, (ptr, len) => {
        const reader = receive(out => api.ghostty_snapshot_decoder_new_buf(0, out, ptr, len));
        try {
          view().setUint32(scratch, 4096, true);
          check(api.ghostty_snapshot_decoder_set(
            reader, types.GhosttySnapshotDecoderOption.values.MAX_CONTINUATION_BYTES, scratch,
          ));
          if (placements) {
            view().setBigUint64(scratch, 10_000_000n, true);
            check(api.ghostty_snapshot_decoder_set(
              reader, types.GhosttySnapshotDecoderOption.values.KITTY_IMAGE_STORAGE_LIMIT, scratch,
            ));
          }
          const decode = viewportOnly ? api.ghostty_snapshot_decoder_ready : api.ghostty_snapshot_decoder_decode;
          const restored = receive(out => decode(reader, out));
          // A bounded viewport may end after READY or after complete image
          // records. Let Ghostty validate and attach those pixels, never
          // interpret a partial tail as terminal output.
          if (viewportOnly && placements) {
            try {
              const offset = types.GhosttySnapshotDecoderData.values.SOURCE_OFFSET;
              for (;;) {
                check(api.ghostty_snapshot_decoder_get(reader, offset, scratch));
                if (view().getUint32(scratch, true) >= len) break;
                check(api.ghostty_snapshot_decoder_next(reader));
              }
            } catch (error) {
              api.ghostty_terminal_free(restored);
              throw error;
            }
          }
          return restored;
        } finally {
          api.ghostty_snapshot_decoder_free(reader);
        }
      });
      let fresh;
      try {
        fresh = receive(out => api.ghostty_render_state_new(0, out));
      } catch (error) {
        api.ghostty_terminal_free(next);
        throw error;
      }
      if (state) api.ghostty_render_state_free(state);
      if (terminal) api.ghostty_terminal_free(terminal);
      resetPictures();
      appliedTheme = undefined;
      terminal = next;
      state = fresh;
      fullPaint = true;
      hitGrid = undefined;
      cursorRow = cursorColumn = null;
      paintedGrid = undefined;
    },
    payload => withBytes(payload, (ptr, len) => api.ghostty_terminal_vt_write(terminal, ptr, len)),
    (...dimensions) => {
      check(api.ghostty_terminal_resize(terminal, ...dimensions));
      generation = undefined;
    },
  );

  let appliedTheme;
  const styleColor = types.GhosttyStyleColor.fields;
  const paletteTag = types.GhosttyStyleColorTag.values.PALETTE;
  function paletteIndex(field) {
    const ptr = scratch + styleLayout.fields[field].offset;
    return view().getUint8(ptr + styleColor.tag.offset) === paletteTag
      ? view().getUint8(ptr + styleColor.value.offset) : -1;
  }

  function readColors() {
    view().setUint32(scratch, colorLayout.size, true);
    check(api.ghostty_render_state_get(state, render.COLORS, scratch));
  }

  function hostTheme() {
    if (disposed || !terminal || !paintedGrid) return undefined;
    readColors();
    const palette = colorLayout.fields.palette;
    return {
      foreground: rgb(scratch + colorLayout.fields.foreground.offset),
      background: rgb(scratch + colorLayout.fields.background.offset),
      ansi: Array.from({ length: 16 }, (_, i) => rgb(scratch + palette.offset + i * palette.size / palette.count)),
    };
  }

  function paint(name) {
    if (disposed || !terminal) return 0;
    const theme = typeof name === "object" ? name : defaultTerminalThemes[name];
    if (theme !== appliedTheme) fullPaint = true;
    appliedTheme = theme;
    check(api.ghostty_render_state_update(state, terminal));
    const cols = uint16(render.COLS);
    const rows = uint16(render.ROWS);
    const width = Math.ceil(cols * cellWidth);
    // Preserve host columns and glyph proportions. Add bounded leading on
    // tall phones without stretching short splits into widely spaced lines.
    const naturalHeight = Math.ceil(rows * cellHeight);
    const height = Math.max(naturalHeight, Math.min(Math.floor(metrics.displayHeight?.() ?? 0),
      Math.floor(naturalHeight * 1.3)));
    if (!cols || !rows || width > 8192 || height > 8192 || width * height > 16_777_216) {
      throw new RangeError("Terminal canvas exceeds its drawing budget");
    }
    // Re-rasterize an enlarged tablet pane at its displayed scale within the
    // same memory budget. Coordinates and the host's character grid stay fixed.
    const displayScale = Math.max(1, (metrics.displayWidth?.() ?? width) / width);
    const pixelRatio = Math.max(1, Math.min(
      Math.min(metrics.pixelRatio ?? 1, 2) * displayScale, 8192 / width, 8192 / height,
      Math.sqrt(16_777_216 / (width * height)),
    ));
    const pixelWidth = Math.floor(width * pixelRatio);
    const pixelHeight = Math.floor(height * pixelRatio);
    const resized = canvas.width !== pixelWidth || canvas.height !== pixelHeight;
    if (resized) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
      if (canvas.style) {
        canvas.style.width = `${width}px`;
        canvas.style.height = `${height}px`;
      }
      if (pixelRatio !== 1) context.setTransform(pixelWidth / width, 0, 0, pixelHeight / height, 0, 0);
    }

    readColors();
    const fg = theme?.foreground ?? rgb(scratch + colorLayout.fields.foreground.offset);
    const bg = theme?.background ?? rgb(scratch + colorLayout.fields.background.offset);
    const cursorColor = theme ? fg : view().getUint8(scratch + colorLayout.fields.cursor_has_value.offset)
      ? rgb(scratch + colorLayout.fields.cursor.offset) : fg;
    background = cssColor(bg);
    view().setUint32(scratch, cursorLayout.size, true);
    check(api.ghostty_render_state_get(state, render.CURSOR, scratch));
    const cursorField = name => scratch + cursorLayout.fields[name].offset;
    const cursor = view().getUint8(cursorField("visible")) && view().getUint8(cursorField("viewport_has_value"))
      ? {
        x: view().getUint16(cursorField("viewport_x"), true),
        y: view().getUint16(cursorField("viewport_y"), true),
        style: view().getInt32(cursorField("visual_style"), true),
      }
      : null;
    cursorRow = cursor?.y ?? null;
    cursorColumn = cursor?.x ?? null;
    paintedGrid = { columns: cols, rows, ink: cssColor(fg) };
    const cursorStyles = types.GhosttyCursorStyle.values;
    updatePictures(cols, rows);
    const all = resized || fullPaint;
    view().setUint32(scratch, iterator, true);
    check(api.ghostty_render_state_get(state, render.ROW_ITERATOR, scratch));

    let painted = 0;
    let currentFill;
    let currentFont;
    const fill = color => {
      if (color === currentFill) return;
      currentFill = color;
      context.fillStyle = cssColor(color);
    };
    context.textBaseline = "alphabetic";
    // Snap in backing pixels, not CSS pixels. Tablet fit-to-width often
    // uses a fractional scale, where two antialiased fills leave a seam.
    const sx = pixelWidth / width, sy = pixelHeight / height;
    const pen = Math.max(1, Math.round(cellWidth * sx / 8));
    const rowEdge = index => Math.round(index * pixelHeight / rows) * height / pixelHeight;
    const columnEdge = x => Math.round(x * pixelWidth / width) * width / pixelWidth;
    while (all ? api.ghostty_render_state_row_iterator_next(iterator)
      : api.ghostty_render_state_row_iterator_next_dirty(iterator, scratch)) {
      if (all) check(api.ghostty_render_state_row_get(iterator, rowKinds.VIEWPORT_Y, scratch));
      const row = view().getUint16(scratch, true);
      if (row >= rows) continue;
      const y = rowEdge(row);
      const rowHeight = rowEdge(row + 1) - y;
      fill(bg);
      context.fillRect(0, y, width, rowHeight);
      // Clip each layer to the dirty row so alpha never accumulates on
      // untouched rows, including when the viewport starts mid-image.
      const drawLayer = layer => {
        for (const pic of pictures) {
          if (pic.layer !== layer || pic.y >= row + 1 || pic.y + pic.h <= row) continue;
          context.save();
          context.beginPath();
          context.rect(0, y, width, rowHeight);
          context.clip();
          context.drawImage(pic.tile, ...pic.source, pic.x * cellWidth, pic.y * height / rows,
            pic.w * cellWidth, pic.h * height / rows);
          context.restore();
        }
      };
      if (pictures.length) drawLayer(layers.BELOW_BACKGROUND);
      const { ptr, count } = rowCells();
      const glyphs = [];
      const color = (kind, fallback) => {
        const result = api.ghostty_render_state_row_cells_get(cells, kind, scratch);
        if (result === results.NO_VALUE) return fallback;
        check(result);
        return rgb(scratch);
      };
      for (let col = 0; col < Math.min(cols, count); col++) {
        // Bulk cell access lets empty default cells skip per-cell WASM calls.
        const cell = ptr + col * cellLayout.size;
        const memory = view();
        const low = memory.getUint32(cell, true);
        if (low === 0 && memory.getUint32(cell + 4, true) === 0) continue;
        const x = col * cellWidth;
        const style = cellStyle(col);
        const has = name => hasFlag(style, name);
        // Read both indices before another Ghostty call reuses scratch.
        const inkIndex = theme ? paletteIndex("fg_color") : -1;
        let paperIndex = theme ? paletteIndex("bg_color") : -1;
        const kind = tag(low);
        if (theme && kind === contentTags.BG_COLOR_PALETTE) {
          paperIndex = (low >>> content.lsb) & 255;
        }
        let ink = theme?.ansi[inkIndex] ?? color(cellKinds.FG_COLOR, fg);
        let paper = theme?.ansi[paperIndex] ?? color(cellKinds.BG_COLOR, bg);
        if (has("inverse")) [ink, paper] = [paper, ink];
        if (paper !== bg || (pictures.length && paperIndex >= 0)) {
          fill(paper);
          context.fillRect(columnEdge(x), y, columnEdge(x + cellWidth) - columnEdge(x), rowHeight);
        }
        if (has("invisible")) continue;
        const value = cellText(low, kind);
        if (!value || value === " ") continue;
        const fontIndex = (has("italic") ? 2 : 0) + (has("bold") ? 1 : 0);
        glyphs.push([x, value, ink, fontIndex]);
      }
      // Draw glyphs after the backgrounds, so a wide character is never
      // overwritten by its trailing cell's background.
      if (pictures.length) drawLayer(layers.BELOW_TEXT);
      const drawsCursor = cursor?.y === row && cursor.x < cols;
      if (drawsCursor) {
        // Allow a touch anywhere in the empty run after the caret, stopping
        // before other TUI controls. Reuse shaped positions from this paint.
        const next = glyphs.find(([x]) => x > cursor.x * cellWidth);
        promptEnd = next ? Math.round(next[0] / cellWidth) : cols;
      }
      if (drawsCursor && cursor.style === cursorStyles.BLOCK) {
        fill(cursorColor);
        context.fillRect(cursor.x * cellWidth, y, cellWidth, rowHeight);
      }
      for (const [x, value, color, fontIndex] of glyphs) {
        if (currentFont !== fontIndex) {
          currentFont = fontIndex;
          context.font = fonts[fontIndex];
        }
        fill(drawsCursor && cursor.style === cursorStyles.BLOCK && x === cursor.x * cellWidth ? bg : color);
        // A font's bearings and line height do not define block geometry.
        // Share pixel boundaries even at fractional tablet zoom and extra leading.
        const cp = value.charCodeAt(0);
        if (cp >= 0x2500 && cp <= 0x257f) {
          const arms = boxArms.get(value);
          if (arms) {
            drawBox(context, value, arms, Math.round(x * sx), Math.round(y * sy),
              Math.round((x + cellWidth) * sx), Math.round((y + rowHeight) * sy), sx, sy, pen);
            continue;
          }
        }
        if (value.length === 1 && cp >= 0x2580 && cp <= 0x2595 && (cp < 0x2591 || cp > 0x2593)) {
          const left = columnEdge(x);
          const right = columnEdge(x + cellWidth);
          const eighth = n => Math.round((y + rowHeight * n / 8) * pixelHeight / height) * height / pixelHeight;
          if (cp === 0x2580 || cp === 0x2594) {
            context.fillRect(left, y, right - left, eighth(cp === 0x2580 ? 4 : 1) - y);
          } else if (cp <= 0x2588) {
            const top = eighth(0x2588 - cp);
            context.fillRect(left, top, right - left, y + rowHeight - top);
          } else if (cp <= 0x258f) {
            const end = columnEdge(x + cellWidth * (0x2590 - cp) / 8);
            context.fillRect(left, y, end - left, rowHeight);
          } else {
            const start = columnEdge(x + cellWidth * (cp === 0x2590 ? 4 : 7) / 8);
            context.fillRect(start, y, right - start, rowHeight);
          }
          continue;
        }
        context.fillText(value, x, y + baseline + Math.floor((Math.round(rowHeight) - cellHeight) / 2));
      }
      if (drawsCursor && cursor.style !== cursorStyles.BLOCK) {
        const x = cursor.x * cellWidth;
        fill(cursorColor);
        if (cursor.style === cursorStyles.UNDERLINE) context.fillRect(x, y + rowHeight - 2, cellWidth, 2);
        else if (cursor.style === cursorStyles.BLOCK_HOLLOW) {
          context.strokeStyle = cssColor(cursorColor);
          context.strokeRect(x + 0.5, y + 0.5, cellWidth - 1, rowHeight - 1);
        } else context.fillRect(x, y, 2, rowHeight);
      }
      if (pictures.length) drawLayer(layers.ABOVE_TEXT);
      painted++;
    }
    check(api.ghostty_render_state_clean(state));
    fullPaint = false;
    hitGrid = undefined;
    check(api.ghostty_terminal_get(terminal, terminalData.MOUSE_TRACKING, scratch));
    if (view().getUint8(scratch)) {
      const range = viewport();
      if (range.offset + range.rows >= range.total) hitGrid = { columns: cols, rows };
    }
    return painted;
  }

  // Offsets in a textarea are UTF-16, whereas a terminal column may be
  // half a wide glyph or an entire multi-codepoint grapheme.
  function textSnapshot(point) {
    if (disposed || !terminal || fullPaint) return { text: "" };
    let rowIndex = 0, offset = 0, hit;
    // Read the same render state as the canvas. Updating it here could consume
    // a pending dirty frame or take a snapshot newer than what's on screen.
    const cols = uint16(render.COLS);
    view().setUint32(scratch, iterator, true);
    check(api.ghostty_render_state_get(state, render.ROW_ITERATOR, scratch));
    const lines = [];
    let line = "";
    while (api.ghostty_render_state_row_iterator_next(iterator)) {
      check(api.ghostty_render_state_row_get(iterator, rowKinds.RAW, scratch));
      const row = view().getBigUint64(scratch, true);
      check(api.ghostty_row_get(row, types.GhosttyRowData.values.WRAP, scratch));
      const wraps = Boolean(view().getUint8(scratch));
      const { ptr, count } = rowCells();
      for (let col = 0; col < Math.min(cols, count); col++) {
        const raw = view().getBigUint64(ptr + col * cellLayout.size, true);
        const width = Number((raw >> wideShift) & wideMask);
        if (width === SPACER_HEAD || width === SPACER_TAIL) continue;
        const low = view().getUint32(ptr + col * cellLayout.size, true);
        const value = low && !hasFlag(cellStyle(col), "invisible") ? cellText(low, tag(low)) : "";
        if (value && value !== " " && point?.row === rowIndex &&
            (point.column === col || (width === WIDE && point.column === col + 1))) {
          hit = { start: offset + line.length, end: offset + line.length + value.length };
        }
        line += value || (width === WIDE ? "  " : " ");
      }
      rowIndex++;
      if (!wraps) {
        lines.push(line.replace(/ +$/, ""));
        offset += lines.at(-1).length + 1;
        line = "";
      }
    }
    if (line) lines.push(line.replace(/ +$/, ""));
    while (lines.at(-1) === "") lines.pop();
    const text = lines.join("\n");
    if (hit && typeof Intl.Segmenter === "function") {
      const word = new Intl.Segmenter(undefined, { granularity: "word" }).segment(text).containing(hit.start);
      if (word?.isWordLike) hit = { start: word.index, end: word.index + word.segment.length };
    }
    return { text, hit };
  }

  function viewport() {
    if (disposed || !terminal) return null;
    check(api.ghostty_terminal_get(terminal, terminalData.SCROLLBAR, scratch));
    const get = name => Number(view().getBigUint64(scratch + scrollbarLayout.fields[name].offset, true));
    return { total: get("total"), offset: get("offset"), rows: get("len") };
  }

  function scrollToRow(row) {
    if (disposed || !terminal) return;
    hitGrid = undefined;
    const memory = view();
    memory.setInt32(scratch + scrollLayout.fields.tag.offset,
      row === undefined ? scrollTags.BOTTOM : scrollTags.ROW, true);
    memory.setUint32(scratch + scrollLayout.fields.value.offset, row ?? 0, true);
    check(api.ghostty_terminal_scroll_viewport(terminal, scratch));
  }

  function gridPoint(grid, clientX, clientY) {
    if (disposed || !grid) return null;
    const { left, top, width, height } = canvas.getBoundingClientRect();
    const column = Math.floor((clientX - left) / width * grid.columns);
    const row = Math.floor((clientY - top) / height * grid.rows);
    if (!(column >= 0 && column < grid.columns && row >= 0 && row < grid.rows)) return null;
    return { column, row, ...grid };
  }

  function hitTest(x, y) {
    return gridPoint(hitGrid, x, y);
  }

  return {
    get sequence() { return stream.sequence; },
    get background() { return background; },
    get cursorRow() { return cursorRow; },
    get mouseTracking() { return Boolean(hitGrid); },
    accept: frame => {
      if (disposed) throw new Error("Terminal mirror has been disposed");
      return stream.accept(frame);
    },
    paint,
    hostTheme,
    setFont,
    visibleText: () => textSnapshot().text,
    selectionAt(x, y) {
      const point = gridPoint(paintedGrid, x, y);
      return point ? textSnapshot(point) : null;
    },
    viewport,
    scrollToRow,
    hitTest,
    inputAnchor() {
      if (!paintedGrid || cursorRow === null) return null;
      const { left, top, width, height } = canvas.getBoundingClientRect();
      return {
        ink: paintedGrid.ink,
        rowHeight: height / paintedGrid.rows,
        x: left + cursorColumn / paintedGrid.columns * width,
        y: top + cursorRow / paintedGrid.rows * height,
      };
    },
    isInputPoint(clientX, clientY, touch = false) {
      if (!paintedGrid || cursorRow === null) return false;
      const { left, top, width, height } = canvas.getBoundingClientRect();
      if (!width || !height || clientX < left || clientX >= left + width) return false;
      const row = Math.floor((clientY - top) / height * paintedGrid.rows);
      const column = Math.floor((clientX - left) / width * paintedGrid.columns);
      if (row !== cursorRow) return false;
      if (!hitGrid || Math.abs(column - cursorColumn) <= 1) return true;
      if (!touch) return false;
      const distance = Math.abs(clientX - left - (cursorColumn + 0.5) * width / paintedGrid.columns);
      return distance <= 22 || (column > cursorColumn && column < promptEnd);
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      resetPictures();
      if (placements) api.ghostty_render_state_image_iterator_free(placements);
      if (state) api.ghostty_render_state_free(state);
      if (terminal) api.ghostty_terminal_free(terminal);
      api.ghostty_render_state_row_cells_free(cells);
      api.ghostty_render_state_row_iterator_free(iterator);
      api.ghostty_wasm_free(scratch, scratchSize);
      api.ghostty_wasm_free(text, textSize);
    },
  };
}
