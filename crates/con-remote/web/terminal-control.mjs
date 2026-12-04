import { InputQueue } from "./input-queue.mjs";

const surfaceId = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;

export class TerminalControl {
  #queue = new InputQueue();
  #base;
  #fetch;
  #flush;
  #taking = false;
  #retired = false;

  constructor(surface, fetchImpl = fetch) {
    if (!surfaceId.test(surface)) throw new TypeError("Invalid terminal surface");
    this.#base = `/api/surfaces/${surface}`;
    this.#fetch = (url, options) => fetchImpl(url, options);
  }

  #post(route, body, signal) {
    return this.#fetch(`${this.#base}/${route}`, {
      method: "POST",
      credentials: "same-origin",
      cache: "no-store",
      redirect: "error",
      headers: { "Content-Type": "application/json" },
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

  /** Retry only the unacknowledged packet from the existing lease, then
   * send newly queued input in order. No timer or network event takes control. */
  flush({ signal } = {}) {
    if (this.#taking) throw new Error("Terminal takeover is pending");
    if (!this.#flush) {
      this.#flush = Promise.resolve().then(() => this.#drain(signal));
    }
    return this.#flush;
  }

  async #drain(signal) {
    try {
      let packet;
      while ((packet = this.#queue.retry() ?? this.#queue.next())) {
        try {
          const response = await this.#post("input", packet, signal);
          if (response.status === 422) {
          const drafts = this.#queue.useLease(null);
          if (drafts?.ambiguous) {
            drafts.unsent.unshift(drafts.ambiguous);
            drafts.ambiguous = null;
          }
          return { state: "rejected", drafts };
        }
        if ([401, 403, 404, 409].includes(response.status)) {
            return { state: "lease_lost", drafts: this.#queue.useLease(null) };
          }
          if (!response.ok) return { state: "unconfirmed" };
          const status = await response.json();
          const { lease_id: lease, sequence } = JSON.parse(packet);
          if (!this.#queue.acknowledge(lease, sequence, status)) return { state: "unconfirmed" };
        } catch {
          return { state: "unconfirmed" };
        }
      }
      return { state: "drained" };
    } finally {
      this.#flush = undefined;
    }
  }
}
