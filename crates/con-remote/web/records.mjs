// A single ordered surface stream. The connection handshake binds the surface
// and epoch. An epoch change opens a new stream and requires a checkpoint.
export const CHECKPOINT = 1;
export const OUTPUT = 2;
export const RESIZE = 3;
export const VIEWPORT_CHECKPOINT = 4;
const HEADER = 16;
const checkpointLimit = 4 * 1024 * 1024;
const limits = { [CHECKPOINT]: checkpointLimit, [VIEWPORT_CHECKPOINT]: checkpointLimit, [OUTPUT]: 64 * 1024, [RESIZE]: 12 };

export function encodeRecord(type, sequence, payload) {
  if (!limits[type] || payload.byteLength > limits[type] || !payload.byteLength) {
    throw new RangeError("Invalid terminal record type or length");
  }
  const frame = new Uint8Array(HEADER + payload.byteLength);
  const header = new DataView(frame.buffer);
  header.setUint8(0, type);
  header.setUint32(4, payload.byteLength);
  if (sequence <= 0n || sequence > 0xffffffffffffffffn) throw new RangeError("Invalid sequence");
  header.setBigUint64(8, sequence);
  frame.set(payload, HEADER);
  return frame;
}

function decodeHeader(bytes) {
  if (bytes.byteLength < HEADER) throw new RangeError("Missing record header");
  const header = new DataView(bytes.buffer, bytes.byteOffset, HEADER);
  const kind = header.getUint8(0);
  const size = header.getUint32(4);
  const sequence = header.getBigUint64(8);
  if (!limits[kind] || size > limits[kind] || !size || !sequence ||
      header.getUint8(1) || header.getUint16(2) || (kind === RESIZE && size !== limits[RESIZE])) {
    throw new RangeError("Invalid terminal record header");
  }
  return { kind, sequence, size };
}

export function decodeRecord(frame) {
  const { kind, sequence, size } = decodeHeader(frame);
  if (frame.byteLength !== HEADER + size) throw new RangeError("Invalid terminal record size");
  return { kind, sequence, payload: frame.subarray(HEADER) };
}

export async function* readRecords(stream) {
  const reader = stream.getReader();
  const header = new Uint8Array(HEADER);
  let headerUsed = 0;
  let pending;
  let used = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      let offset = 0;
      while (offset < value.byteLength) {
        if (!pending) {
          const tail = value.subarray(offset);
          if (!headerUsed && tail.byteLength >= HEADER) {
            const end = HEADER + decodeHeader(tail).size;
            if (tail.byteLength >= end) {
              yield tail.subarray(0, end);
              offset += end;
              continue;
            }
          }
          const count = Math.min(HEADER - headerUsed, tail.byteLength);
          header.set(tail.subarray(0, count), headerUsed);
          offset += count;
          headerUsed += count;
          if (headerUsed !== HEADER) continue;
          pending = new Uint8Array(HEADER + decodeHeader(header).size);
          pending.set(header);
          used = HEADER;
          headerUsed = 0;
        }
        const count = Math.min(pending.byteLength - used, value.byteLength - offset);
        pending.set(value.subarray(offset, offset + count), used);
        offset += count;
        used += count;
        if (used === pending.byteLength) {
          yield pending;
          pending = undefined;
        }
      }
    }
    if (headerUsed || pending) throw new RangeError("Interrupted terminal record");
  } finally {
    try { await reader.cancel(); } catch { /* Preserve the stream's original failure. */ }
    reader.releaseLock();
  }
}

export function decodeSize(payload) {
  if (payload.byteLength !== 12) throw new RangeError("Invalid resize length");
  const data = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
  const dimensions = [data.getUint16(0), data.getUint16(2), data.getUint32(4), data.getUint32(8)];
  if (dimensions.some(value => !value || value > 1024)) throw new RangeError("Invalid terminal dimensions");
  return dimensions;
}

export class SurfaceStream {
  #sequence = 0n;
  #needsSnapshot = true;
  #restore;
  #write;
  #resize;

  constructor(restore, write, resize) {
    this.#restore = restore;
    this.#write = write;
    this.#resize = resize;
  }

  get sequence() { return this.#sequence; }

  accept(frame) {
    const { kind, sequence, payload } = decodeRecord(frame);
    if (sequence <= this.#sequence) return "duplicate";
    if (kind === CHECKPOINT || kind === VIEWPORT_CHECKPOINT) {
      this.#restore(payload, kind === VIEWPORT_CHECKPOINT);
      this.#sequence = sequence;
      this.#needsSnapshot = false;
      return "applied";
    }
    if (this.#needsSnapshot || sequence !== this.#sequence + 1n) {
      this.#needsSnapshot = true;
      return "resync";
    }
    if (kind === RESIZE) this.#resize(...decodeSize(payload));
    else this.#write(payload);
    this.#sequence = sequence;
    return "applied";
  }
}
