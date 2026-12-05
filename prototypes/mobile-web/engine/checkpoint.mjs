import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { performance } from "node:perf_hooks";
import { CHECKPOINT, OUTPUT, RESIZE, decodeSize, encodeRecord, SurfaceStream } from "../../../crates/con-remote/web/records.mjs";

const path = process.argv[2] ?? new URL("./ghostty-vt-1.0.2-small.wasm", import.meta.url);
const { instance } = await WebAssembly.instantiate(await readFile(path));
const api = instance.exports;
const utf8 = new TextEncoder();
const decoder = new TextDecoder();
const memory = () => new DataView(api.memory.buffer);
const bytes = (ptr, len) => new Uint8Array(api.memory.buffer, ptr, len);
const jsonAddress = api.ghostty_type_json();
const jsonBytes = bytes(jsonAddress, api.memory.buffer.byteLength - jsonAddress);
const layout = JSON.parse(decoder.decode(jsonBytes.subarray(0, jsonBytes.indexOf(0))));
const success = layout.types.GhosttyResult.values.SUCCESS;
const check = (code, action) => assert.equal(code, success, action);

function receiveHandle(create) {
  const ptr = api.ghostty_wasm_alloc_opaque();
  assert.ok(ptr);
  try {
    check(create(ptr), "create handle");
    const handle = api.ghostty_wasm_take_opaque(ptr);
    assert.ok(handle);
    return handle;
  } finally {
    api.ghostty_wasm_free_opaque(ptr);
  }
}

function withBytes(data, consume) {
  const ptr = api.ghostty_wasm_alloc(data.length);
  assert.ok(ptr);
  try {
    bytes(ptr, data.length).set(data);
    return consume(ptr, data.length);
  } finally {
    api.ghostty_wasm_free(ptr, data.length);
  }
}

function copyOutput(produce) {
  const outPtr = api.ghostty_wasm_alloc_opaque();
  const outLen = api.ghostty_wasm_alloc(4);
  assert.equal(layout.abi.usize_size, 4);
  assert.ok(outPtr && outLen);
  try {
    check(produce(outPtr, outLen), "produce bytes");
    const ptr = api.ghostty_wasm_take_opaque(outPtr);
    const len = memory().getUint32(outLen, true);
    try { return bytes(ptr, len).slice(); }
    finally { api.ghostty_free(0, ptr, len); }
  } finally {
    api.ghostty_wasm_free_opaque(outPtr);
    api.ghostty_wasm_free(outLen, 4);
  }
}

const createTerminal = () => {
  const terminal = receiveHandle(out => api.ghostty_terminal_new(0, out, 100, 36));
  withBytes(new Uint8Array([0, 16, 0, 0]), ptr => {
    const option = layout.types.GhosttyTerminalOption.values.CONTINUATION_MAX_BYTES;
    check(api.ghostty_terminal_set(terminal, option, ptr), "enable parser continuation");
  });
  return terminal;
};
const write = (terminal, data) => withBytes(data, (ptr, len) => api.ghostty_terminal_vt_write(terminal, ptr, len));
const snapshot = terminal => copyOutput((out, len) => api.ghostty_snapshot_encode_alloc(terminal, 0, out, len));

function restore(checkpoint) {
  return withBytes(checkpoint, (ptr, len) => {
    const reader = receiveHandle(out => api.ghostty_snapshot_decoder_new_buf(0, out, ptr, len));
    try {
      withBytes(new Uint8Array([0, 16, 0, 0]), limit => {
        const option = layout.types.GhosttySnapshotDecoderOption.values.MAX_CONTINUATION_BYTES;
        check(api.ghostty_snapshot_decoder_set(reader, option, limit), "bound parser continuation");
      });
      return receiveHandle(out => api.ghostty_snapshot_decoder_decode(reader, out));
    } finally {
      api.ghostty_snapshot_decoder_free(reader);
    }
  });
}

function output(terminal) {
  const formatter = receiveHandle(out => api.ghostty_formatter_terminal_new(0, out, terminal));
  try {
    const emit = layout.types.GhosttyFormatterOption.values.EMIT;
    const html = layout.types.GhosttyFormatterFormat.values.HTML;
    const option = api.ghostty_wasm_alloc(4);
    try {
      memory().setInt32(option, html, true);
      check(api.ghostty_formatter_set(formatter, emit, option), "formatter HTML");
    } finally {
      api.ghostty_wasm_free(option, 4);
    }
    return decoder.decode(copyOutput((out, len) => api.ghostty_formatter_format_alloc(formatter, 0, out, len)));
  } finally {
    api.ghostty_formatter_free(formatter);
  }
}

function dirtyRows(state, terminal, consumeRow = () => {}) {
  check(api.ghostty_render_state_update(state, terminal), "render state update");
  const iterator = receiveHandle(out => api.ghostty_render_state_row_iterator_new(0, out));
  const iterPtr = api.ghostty_wasm_alloc(4);
  const rowPtr = api.ghostty_wasm_alloc(2);
  try {
    memory().setUint32(iterPtr, iterator, true);
    const option = layout.types.GhosttyRenderStateData.values.ROW_ITERATOR;
    check(api.ghostty_render_state_get(state, option, iterPtr), "fetch row iterator");
    const rows = [];
    while (api.ghostty_render_state_row_iterator_next_dirty(iterator, rowPtr)) {
      const row = memory().getUint16(rowPtr, true);
      rows.push(row);
      consumeRow(row, iterator);
    }
    check(api.ghostty_render_state_clean(state), "clean rendered rows");
    return rows;
  } finally {
    api.ghostty_wasm_free(iterPtr, 4);
    api.ghostty_wasm_free(rowPtr, 2);
    api.ghostty_render_state_row_iterator_free(iterator);
  }
}

function projectExampleRow(iterator) {
  const rowKinds = layout.types.GhosttyRenderStateRowData.values;
  const cellBits = layout.types.GhosttyCell.bits;
  const field = (raw, { lsb, width }) => Number((raw >> BigInt(lsb)) & ((1n << BigInt(width)) - 1n));
  const buffer = api.ghostty_wasm_alloc(layout.types.GhosttyCellsView.size);
  try {
    check(api.ghostty_render_state_row_get(iterator, rowKinds.CELLS_RAW, buffer), "fetch bulk cells");
    const { fields } = layout.types.GhosttyCellsView;
    const ptr = memory().getUint32(buffer + fields.ptr.offset, true);
    const len = memory().getUint32(buffer + fields.len.offset, true);
    const cells = [];
    for (let x = 0; x < len; x++) {
      const raw = memory().getBigUint64(ptr + x * layout.types.GhosttyCell.size, true);
      cells.push({
        content: field(raw, cellBits.content),
        tag: field(raw, cellBits.content_tag),
        width: field(raw, cellBits.wide),
        style: field(raw, cellBits.style_id),
      });
    }
    return cells;
  } finally {
    api.ghostty_wasm_free(buffer, layout.types.GhosttyCellsView.size);
  }
}

const host = createTerminal();
try {
  // Join during an alternate-screen TUI and resume with cursor-relative VT.
  write(host, utf8.encode("\x1b[?1049h\x1b[2J\x1b[H\x1b[31mClaude · 你好 🧑🏽‍💻\x1b[0m\r\nWaiting for input"));
  const nativeCheckpointPath = process.argv[3];
  const checkpoint = nativeCheckpointPath ? await readFile(nativeCheckpointPath) : snapshot(host);
  let phone;
  const stream = new SurfaceStream(payload => {
    const replacement = restore(payload);
    if (phone) api.ghostty_terminal_free(phone);
    phone = replacement;
  }, payload => write(phone, payload), (...dimensions) => {
    check(api.ghostty_terminal_resize(phone, ...dimensions), "apply remote resize");
  });
  try {
    const first = encodeRecord(CHECKPOINT, 1n, checkpoint);
    assert.equal(stream.accept(first), "applied");
    assert.equal(output(phone), output(host));
    const tail = utf8.encode("\x1b[2;1H\x1b[2KApproved\x1b[3;5H\x1b[32m继续\x1b[0m");
    write(host, tail);
    const update = encodeRecord(OUTPUT, 2n, tail);
    assert.equal(stream.accept(update), "applied");
    assert.equal(stream.accept(update), "duplicate");
    assert.equal(output(phone), output(host));
    assert.match(output(phone), /Approved/);
    assert.match(output(phone), /&#32487;&#32493;/);
    assert.match(output(phone), /&#20320;&#22909;/);
    assert.match(output(phone), /color: var\(--vt-palette-2\)/);
    const skipped = utf8.encode("\x1b[4;1HLost record");
    write(host, skipped);
    write(host, tail);
    assert.equal(stream.accept(encodeRecord(OUTPUT, 4n, tail)), "resync");
    assert.equal(stream.accept(encodeRecord(OUTPUT, 3n, skipped)), "resync");
    assert.equal(stream.accept(encodeRecord(CHECKPOINT, 5n, snapshot(host))), "applied");
    assert.equal(output(phone), output(host));
    assert.throws(() => stream.accept(update.subarray(0, 18)), RangeError);

    const splitGlyph = utf8.encode("桥");
    write(host, splitGlyph.subarray(0, 1));
    assert.equal(stream.accept(encodeRecord(CHECKPOINT, 6n, snapshot(host))), "applied");
    write(host, splitGlyph.subarray(1));
    assert.equal(stream.accept(encodeRecord(OUTPUT, 7n, splitGlyph.subarray(1))), "applied");
    assert.equal(output(phone), output(host));
    assert.match(output(phone), /&#26725;/);

    const state = receiveHandle(out => api.ghostty_render_state_new(0, out));
    let singleEditRows;
    try {
      let titleRow;
      assert.equal(dirtyRows(state, phone, (y, iterator) => {
        if (y === 0) titleRow = projectExampleRow(iterator);
      }).length, 36);
      const widths = layout.types.GhosttyCellWide.values;
      const chinese = titleRow.findIndex(cell => cell.content === "你".codePointAt(0));
      assert.ok(chinese >= 0);
      assert.equal(titleRow[chinese].width, widths.WIDE);
      assert.equal(titleRow[chinese + 1].width, widths.SPACER_TAIL);
      assert.ok(titleRow[chinese].style > 0);
      const graphemeTag = layout.types.GhosttyCellContentTag.values.CODEPOINT_GRAPHEME;
      assert.ok(titleRow.some(cell => cell.tag === graphemeTag));
      assert.deepEqual(dirtyRows(state, phone), []);
      const edit = utf8.encode("\x1b[8;1HOne changed row");
      assert.equal(stream.accept(encodeRecord(OUTPUT, 8n, edit)), "applied");
      singleEditRows = dirtyRows(state, phone);
      // Ghostty invalidates both the old cursor row and the written row.
      assert.deepEqual(singleEditRows, [2, 7]);

      const resize = new Uint8Array(12);
      const dimensions = new DataView(resize.buffer);
      dimensions.setUint16(0, 80);
      dimensions.setUint16(2, 28);
      dimensions.setUint32(4, 8);
      dimensions.setUint32(8, 16);
      assert.throws(() => stream.accept(encodeRecord(RESIZE, 9n, resize.subarray(0, 8))), RangeError);
      assert.equal(stream.accept(encodeRecord(RESIZE, 9n, resize)), "applied");
      assert.equal(dirtyRows(state, phone).length, 28);
      check(api.ghostty_terminal_resize(host, ...decodeSize(resize)), "resize desktop");
      write(host, edit);
      assert.equal(stream.accept(encodeRecord(OUTPUT, 10n, edit)), "applied");
      assert.equal(output(phone), output(host));
    } finally {
      api.ghostty_render_state_free(state);
    }
    const iterations = 250;
    const started = performance.now();
    for (let i = 0; i < iterations; i++) api.ghostty_terminal_free(restore(checkpoint));
    console.log(JSON.stringify({
      checkpointBytes: checkpoint.length, incrementalBytes: tail.length, incrementalWireBytes: update.length,
      singleEditRows, meanDecodeMs: (performance.now() - started) / iterations,
      tests: "alternate screen, style, CJK, emoji, cursor-relative continuation, duplicate, gap, resync, malformed length, partial UTF-8, Ghostty dirty rows, bulk cell widths/styles, ordered resize",
    }, null, 2));
  } finally {
    if (phone) api.ghostty_terminal_free(phone);
  }
} finally {
  api.ghostty_terminal_free(host);
}
