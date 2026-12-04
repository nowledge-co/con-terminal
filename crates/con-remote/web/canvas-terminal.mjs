import { SurfaceStream } from "./records.mjs";

// The host supplies VT state and dimensions. CSS can scale this canvas to fit
// the available screen without changing the terminal's character grid.
export async function openCanvasTerminal(wasm, canvas, metrics) {
  const context = canvas.getContext("2d", { alpha: false });
  if (!context) throw new Error("Canvas 2D is unavailable");
  const { cellWidth, cellHeight, baseline, font } = metrics;
  if (![cellWidth, cellHeight, baseline].every(Number.isFinite) ||
      cellWidth < 1 || cellHeight < 1 || baseline < 0 || baseline > cellHeight) {
    throw new RangeError("Invalid terminal font metrics");
  }
  const { instance } = await WebAssembly.instantiate(wasm);
  const api = instance.exports;
  const decoder = new TextDecoder();
  const view = () => new DataView(api.memory.buffer);
  const bytes = (ptr, len) => new Uint8Array(api.memory.buffer, ptr, len);
  const start = api.ghostty_type_json();
  const json = bytes(start, api.memory.buffer.byteLength - start);
  const { types } = JSON.parse(decoder.decode(json.subarray(0, json.indexOf(0))));
  const results = types.GhosttyResult.values;
  const render = types.GhosttyRenderStateData.values;
  const rowKinds = types.GhosttyRenderStateRowData.values;
  const cellKinds = types.GhosttyRenderStateRowCellsData.values;
  const colorLayout = types.GhosttyRenderStateColors;
  const textLayout = types.GhosttyBuffer;
  const styleLayout = types.GhosttyStyle;
  const cursorLayout = types.GhosttyRenderStateCursor;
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
  const iterator = receive(out => api.ghostty_render_state_row_iterator_new(0, out));
  const cells = receive(out => api.ghostty_render_state_row_cells_new(0, out));
  const scratchSize = Math.max(colorLayout.size, styleLayout.size, textLayout.size, cursorLayout.size);
  const scratch = alloc(scratchSize);
  const textSize = 1024;
  const text = alloc(textSize);
  const rgb = ptr => `rgb(${bytes(ptr, 3).join(",")})`;
  const uint16 = (field) => {
    check(api.ghostty_render_state_get(state, field, scratch));
    return view().getUint16(scratch, true);
  };

  const stream = new SurfaceStream(
    payload => {
      const next = withBytes(payload, (ptr, len) => {
        const reader = receive(out => api.ghostty_snapshot_decoder_new_buf(0, out, ptr, len));
        try {
          view().setUint32(scratch, 4096, true);
          check(api.ghostty_snapshot_decoder_set(
            reader, types.GhosttySnapshotDecoderOption.values.MAX_CONTINUATION_BYTES, scratch,
          ));
          return receive(out => api.ghostty_snapshot_decoder_decode(reader, out));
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
      terminal = next;
      state = fresh;
      fullPaint = true;
    },
    payload => withBytes(payload, (ptr, len) => api.ghostty_terminal_vt_write(terminal, ptr, len)),
    (...dimensions) => check(api.ghostty_terminal_resize(terminal, ...dimensions)),
  );

  function paint() {
    if (disposed || !terminal) return 0;
    check(api.ghostty_render_state_update(state, terminal));
    const cols = uint16(render.COLS);
    const rows = uint16(render.ROWS);
    const width = Math.ceil(cols * cellWidth);
    const height = Math.ceil(rows * cellHeight);
    if (!cols || !rows || width > 8192 || height > 8192 || width * height > 16_777_216) {
      throw new RangeError("Terminal canvas exceeds its drawing budget");
    }
    const pixelRatio = Math.max(1, Math.min(
      metrics.pixelRatio ?? 1, 2, 8192 / width, 8192 / height,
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

    view().setUint32(scratch, colorLayout.size, true);
    check(api.ghostty_render_state_get(state, render.COLORS, scratch));
    const fg = rgb(scratch + colorLayout.fields.foreground.offset);
    const bg = rgb(scratch + colorLayout.fields.background.offset);
    background = bg;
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
    const cursorStyles = types.GhosttyCursorStyle.values;
    const all = resized || fullPaint;
    view().setUint32(scratch, iterator, true);
    check(api.ghostty_render_state_get(state, render.ROW_ITERATOR, scratch));

    let painted = 0;
    while (all ? api.ghostty_render_state_row_iterator_next(iterator)
      : api.ghostty_render_state_row_iterator_next_dirty(iterator, scratch)) {
      if (all) check(api.ghostty_render_state_row_get(iterator, rowKinds.VIEWPORT_Y, scratch));
      const row = view().getUint16(scratch, true);
      if (row >= rows) continue;
      const y = row * cellHeight;
      context.fillStyle = bg;
      context.fillRect(0, y, width, cellHeight);
      view().setUint32(scratch, cells, true);
      check(api.ghostty_render_state_row_get(iterator, rowKinds.CELLS, scratch));

      check(api.ghostty_render_state_row_get(iterator, rowKinds.CELLS_RAW, scratch));
      const rawLayout = types.GhosttyCellsView.fields;
      const rawPtr = view().getUint32(scratch + rawLayout.ptr.offset, true);
      const rawCount = view().getUint32(scratch + rawLayout.len.offset, true);
      const cellSize = types.GhosttyCell.size;
      const flags = types.GhosttyStyleFlags.bits;
      const glyphs = [];
      const color = (kind, fallback) => {
        const result = api.ghostty_render_state_row_cells_get(cells, kind, scratch);
        if (result === results.NO_VALUE) return fallback;
        check(result);
        return rgb(scratch);
      };
      for (let col = 0; col < Math.min(cols, rawCount); col++) {
        // Bulk cell access lets empty default cells skip per-cell WASM calls.
        if (view().getBigUint64(rawPtr + col * cellSize, true) === 0n) continue;
        const x = col * cellWidth;
        check(api.ghostty_render_state_row_cells_select(cells, col));
        check(api.ghostty_render_state_row_cells_get(cells, cellKinds.STYLE, scratch));
        const style = view().getUint16(scratch + styleLayout.fields.flags.offset, true);
        const has = name => (style & (1 << flags[name].lsb)) !== 0;
        let ink = color(cellKinds.FG_COLOR, fg);
        let paper = color(cellKinds.BG_COLOR, bg);
        if (has("inverse")) [ink, paper] = [paper, ink];
        if (paper !== bg) {
          context.fillStyle = paper;
          context.fillRect(x, y, cellWidth, cellHeight);
        }
        if (has("invisible")) continue;
        view().setUint32(scratch + textLayout.fields.ptr.offset, text, true);
        view().setUint32(scratch + textLayout.fields.cap.offset, textSize, true);
        const rc = api.ghostty_render_state_row_cells_get(cells, cellKinds.GRAPHEMES_UTF8, scratch);
        if (rc === results.OUT_OF_SPACE) continue;
        check(rc);
        const len = view().getUint32(scratch + textLayout.fields.len.offset, true);
        if (!len) continue;
        const value = decoder.decode(bytes(text, len));
        const glyphFont = `${has("italic") ? "italic " : ""}${has("bold") ? "bold " : ""}${font}`;
        glyphs.push([x, value, ink, glyphFont]);
      }
      // Draw glyphs after the backgrounds, so a wide character is never
      // overwritten by its trailing cell's background.
      const drawsCursor = cursor?.y === row && cursor.x < cols;
      if (drawsCursor && cursor.style === cursorStyles.BLOCK) {
        context.fillStyle = fg;
        context.fillRect(cursor.x * cellWidth, y, cellWidth, cellHeight);
      }
      context.textBaseline = "alphabetic";
      for (const [x, value, color, glyphFont] of glyphs) {
        if (context.font !== glyphFont) context.font = glyphFont;
        context.fillStyle = drawsCursor && cursor.style === cursorStyles.BLOCK && x === cursor.x * cellWidth ? bg : color;
        context.fillText(value, x, y + baseline);
      }
      if (drawsCursor && cursor.style !== cursorStyles.BLOCK) {
        const x = cursor.x * cellWidth;
        context.fillStyle = fg;
        if (cursor.style === cursorStyles.UNDERLINE) context.fillRect(x, y + cellHeight - 2, cellWidth, 2);
        else if (cursor.style === cursorStyles.BLOCK_HOLLOW) {
          context.strokeStyle = fg;
          context.strokeRect(x + 0.5, y + 0.5, cellWidth - 1, cellHeight - 1);
        } else context.fillRect(x, y, 2, cellHeight);
      }
      painted++;
    }
    check(api.ghostty_render_state_clean(state));
    fullPaint = false;
    return painted;
  }

  return {
    get sequence() { return stream.sequence; },
    get background() { return background; },
    accept: frame => {
      if (disposed) throw new Error("Terminal mirror has been disposed");
      return stream.accept(frame);
    },
    paint,
    dispose() {
      if (disposed) return;
      disposed = true;
      if (state) api.ghostty_render_state_free(state);
      if (terminal) api.ghostty_terminal_free(terminal);
      api.ghostty_render_state_row_cells_free(cells);
      api.ghostty_render_state_row_iterator_free(iterator);
      api.ghostty_wasm_free(scratch, scratchSize);
      api.ghostty_wasm_free(text, textSize);
    },
  };
}
