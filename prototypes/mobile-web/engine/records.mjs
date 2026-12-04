// A single ordered surface stream. The connection handshake binds the surface
// and epoch. An epoch change opens a new stream and requires a checkpoint.
export const CHECKPOINT = 1;
export const OUTPUT = 2;
export const RESIZE = 3;
const HEADER = 16;
const limits = { [CHECKPOINT]: 4 * 1024 * 1024, [OUTPUT]: 64 * 1024, [RESIZE]: 12 };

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

export function decodeRecord(frame) {
  if (frame.byteLength < HEADER) throw new RangeError("Missing record header");
  const header = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
  const kind = header.getUint8(0);
  const size = header.getUint32(4);
  const sequence = header.getBigUint64(8);
  if (!limits[kind] || size > limits[kind] || !size || !sequence ||
      header.getUint8(1) || header.getUint16(2) || size !== frame.byteLength - HEADER) {
    throw new RangeError("Invalid terminal record");
  }
  return { kind, sequence, payload: frame.subarray(HEADER) };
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

  accept(frame) {
    const { kind, sequence, payload } = decodeRecord(frame);
    if (sequence <= this.#sequence) return "duplicate";
    if (kind === CHECKPOINT) {
      this.#restore(payload);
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
