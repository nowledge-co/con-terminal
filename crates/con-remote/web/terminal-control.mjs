import { InputQueue } from "./input-queue.mjs";

const socketWindow = 8;
const surfaceId = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;

export class TerminalControl {
  #queue = new InputQueue();
  #base;
  #fetch;
  #flush;
  #refill;
  #taking = false;
  #retired = false;
  #epoch;

  constructor(surface, fetchImpl = fetch, { epoch } = {}) {
    if (!surfaceId.test(surface)) throw new TypeError("Invalid terminal surface");
    this.#epoch = epoch;
    this.#base = `/api/surfaces/${surface}`;
    this.#fetch = (url, options) => fetchImpl(url, options);
  }

  #post(route, body, signal) {
    const deadline = AbortSignal.timeout(8_000);
    signal = signal ? AbortSignal.any([signal, deadline]) : deadline;
    return this.#fetch(`${this.#base}/${route}`, {
      method: "POST",
      credentials: "same-origin",
      cache: "no-store",
      redirect: "error",
      headers: {
        "Content-Type": "application/json",
        ...(route === "control" && this.#epoch && { "Con-Output-Epoch": this.#epoch }),
      },
      body,
      signal,
    });
  }

  /** Call only from an explicit user takeover action. An ambiguous response
   * must never trigger a second takeover without another user action. */
  async takeControl({ signal } = {}) {
    if (this.#flush || this.#taking || this.#retired) throw new Error("Terminal control request already pending");
    this.#taking = true;
    const drafts = this.#queue.useLease(null);
    try {
      const response = await this.#post("control", undefined, signal);
      if (!response.ok) {
        const state = response.status >= 500 || response.status === 408 ? "uncertain" : "denied";
        return { state, status: response.status, drafts };
      }
      const { lease_id: lease } = await response.json();
      if (!surfaceId.test(lease ?? "")) throw new Error("Missing input lease");
      if (this.#retired) return { state: "uncertain", drafts };
      this.#queue.useLease(lease);
      return { state: "controlled", drafts };
    } catch {
      return { state: "uncertain", drafts };
    } finally {
      this.#taking = false;
    }
  }

  retire() {
    this.#retired = true;
    return this.#queue.useLease(null);
  }

  enqueue(input) {
    return !this.#taking && this.#queue.add(input);
  }

  async queueImage(blob, { signal } = {}) {
    const lease = this.#queue.lease;
    if (!lease || this.#taking || this.#retired) return { state: "lease_lost" };
    try {
      const response = await this.#fetch(`${this.#base}/images`, {
        method: "POST",
        credentials: "same-origin",
        cache: "no-store",
        redirect: "error",
        headers: { "Content-Type": "application/octet-stream", "Con-Input-Lease": lease },
        body: blob,
        signal,
      });
      if (this.#queue.lease !== lease) return { state: "lease_lost" };
      if ([401, 403, 404, 409].includes(response.status)) {
        return { state: "lease_lost", drafts: this.#queue.useLease(null) };
      }
      if (!response.ok) return { state: "upload_failed", status: response.status };
      const { upload_id: uploadId } = await response.json();
      if (this.#queue.lease !== lease) return { state: "lease_lost" };
      if (!surfaceId.test(uploadId ?? "")) return { state: "upload_failed" };
      return this.enqueue({ kind: "attachment", upload_id: uploadId })
        ? { state: "queued", uploadId }
        : { state: "queue_full" };
    } catch {
      return { state: "upload_failed" };
    }
  }

  /** Retry only the unacknowledged packet from the existing lease, then
   * send newly queued input in order. No timer or network event takes control. */
  flush({ signal, sendInput } = {}) {
    if (this.#taking) throw new Error("Terminal takeover is pending");
    if (!this.#flush) {
      this.#flush = Promise.resolve().then(() => this.#drain(signal, sendInput));
    } else {
      this.#refill?.();
    }
    return this.#flush;
  }

  async #drain(signal, sendInput) {
    const replies = new Map();
    if (sendInput) {
      const schedule = packet => {
        if (!replies.has(packet)) replies.set(packet, sendInput(packet).catch(() => null));
      };
      this.#refill = () => {
        this.#queue.pendingPackets().forEach(schedule);
        let packet;
        while ((packet = this.#queue.next(socketWindow))) schedule(packet);
      };
      this.#refill();
    }
    const uploads = [];
    const result = (state, drafts) => ({
      state, ...(drafts !== undefined && { drafts }), ...(uploads.length && { uploads }),
    });
    try {
      let packet;
      while ((packet = this.#queue.retry() ?? this.#queue.next())) {
        try {
          let reply;
          if (sendInput) {
            reply = await replies.get(packet);
          } else {
            const response = await this.#post("input", packet, signal);
            reply = { status: response.status, result: response.ok ? await response.json() : null };
          }
          if (!reply) return result("unconfirmed");
          if (reply.status === 422 || reply.status === 410) {
            const drafts = this.#queue.useLease(null);
            if (drafts?.ambiguous) {
              drafts.unsent.unshift(drafts.ambiguous);
              drafts.ambiguous = null;
            }
            return result(reply.status === 410 ? "image_expired" : "rejected", drafts);
          }
          if ([401, 403, 404, 409].includes(reply.status)) {
            return result("lease_lost", this.#queue.useLease(null));
          }
          if (reply.status !== 200) return result("unconfirmed");
          const { lease_id: lease, sequence, input } = JSON.parse(packet);
          if (!this.#queue.acknowledge(lease, sequence, reply.result)) return result("unconfirmed");
          if (input.kind === "attachment") uploads.push(input.upload_id);
          replies.delete(packet);
          this.#refill?.();
        } catch {
          return result("unconfirmed");
        }
      }
      return result("drained");
    } finally {
      this.#refill = undefined;
      this.#flush = undefined;
    }
  }
}
