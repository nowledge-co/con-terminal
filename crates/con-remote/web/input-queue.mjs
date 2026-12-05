const MAX_PENDING = 32;
const MAX_QUEUE_BYTES = 256 * 1024;
const MAX_JOINED_WIRE_BYTES = 4096;
const MAX_SEQUENCE = 0xffffffffffffffffn;
const encoder = new TextEncoder();

export class InputQueue {
  #lease = null;
  #sequence = 0n;
  #inFlight = null;
  #waiting = [];
  #bytes = 0;

  get lease() { return this.#lease; }

  /** Start a new confirmed lease, returning unsent and ambiguous input for UI
   *  recovery. A reconnect with the same lease may replay the same packet. */
  useLease(id) {
    if (id !== null && (typeof id !== "string" || !/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(id))) {
      throw new TypeError("Invalid input lease");
    }
    id = id?.toLowerCase() ?? null;
    if (id === this.#lease) return null;
    const previous = {
      ambiguous: this.#inFlight?.input ?? null,
      unsent: this.#waiting.map(entry => entry.input),
    };
    this.#lease = id;
    this.#sequence = 0n;
    this.#inFlight = null;
    this.#waiting = [];
    this.#bytes = 0;
    return previous;
  }

  add(input) {
    if (!this.#lease || this.#sequence + BigInt(this.#waiting.length) >= MAX_SEQUENCE) return false;
    const wire = JSON.stringify(input);
    const bytes = encoder.encode(wire).byteLength;
    // Drain the first key immediately. While its reply is in flight, adjacent
    // committed text can share the next write without changing terminal order.
    const tail = this.#waiting.at(-1);
    if (this.#inFlight && input.kind === "text" && tail?.input.kind === "text" &&
        tail.bytes + bytes <= MAX_JOINED_WIRE_BYTES) {
      const joined = { kind: "text", text: tail.input.text + input.text };
      const joinedWire = JSON.stringify(joined);
      const joinedBytes = encoder.encode(joinedWire).byteLength;
      const extra = joinedBytes - tail.bytes;
      if (this.#bytes + extra > MAX_QUEUE_BYTES - 128) return false;
      this.#waiting[this.#waiting.length - 1] = { input: joined, wire: joinedWire, bytes: joinedBytes };
      this.#bytes += extra;
      return true;
    }
    if (this.#waiting.length + (this.#inFlight ? 1 : 0) >= MAX_PENDING ||
        this.#bytes + bytes > MAX_QUEUE_BYTES - 128) return false;
    // Capture the intention now so a later DOM change cannot change a retry.
    this.#waiting.push({ input: JSON.parse(wire), wire, bytes });
    this.#bytes += bytes;
    return true;
  }

  next() {
    if (this.#inFlight) return null;
    const item = this.#waiting.shift();
    if (!item) return null;
    this.#sequence++;
    const lease = JSON.stringify(this.#lease);
    const packet = `{"lease_id":${lease},"sequence":"${this.#sequence}","input":${item.wire}}`;
    this.#inFlight = { ...item, packet };
    return packet;
  }

  retry() {
    return this.#inFlight?.packet ?? null;
  }

  acknowledge(lease, sequence, status) {
    if (!this.#inFlight || lease !== this.#lease || sequence !== this.#sequence.toString()) return false;
    if (status !== "applied" && status !== "duplicate") return false;
    this.#bytes -= this.#inFlight.bytes;
    this.#inFlight = null;
    return true;
  }
}
