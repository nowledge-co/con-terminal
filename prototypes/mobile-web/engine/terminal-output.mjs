import { readRecords } from "./records.mjs";

const recordType = "application/vnd.con.terminal-records.v1";
const uuid = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;

export class OutputRequestError extends Error {
  constructor(status) {
    super(`Terminal output request failed (${status})`);
    this.status = status;
  }
}

// A cursor belongs to one surface and one live renderer. Reconnect keeps
// that renderer's state until a new epoch or checkpoint arrives.
export class TerminalOutput {
  #surface;
  #makeRenderer;
  #renderer;
  #epoch;
  #connecting = false;

  constructor(surface, makeRenderer) {
    if (!uuid.test(surface)) throw new TypeError("Invalid terminal surface");
    this.#surface = surface;
    this.#makeRenderer = makeRenderer;
  }

  async connect({ signal, fetchImpl = fetch } = {}) {
    if (this.#connecting) throw new Error("Terminal output is already connected");
    this.#connecting = true;
    try {
      const sequence = this.#renderer?.sequence;
      const resume = sequence ? { epoch: this.#epoch, sequence: sequence.toString() } : null;
      const response = await fetchImpl(`/api/surfaces/${this.#surface}/output`, {
        method: "POST",
        credentials: "same-origin",
        cache: "no-store",
        redirect: "error",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ resume }),
        signal,
      });
      if (!response.ok) throw new OutputRequestError(response.status);
      const epoch = response.headers.get("con-terminal-epoch");
      if (!uuid.test(epoch ?? "") || response.headers.get("content-type") !== recordType || !response.body) {
        await response.body?.cancel();
        throw new Error("Invalid terminal output response");
      }
      if (epoch !== this.#epoch || !this.#renderer) {
        const renderer = await Promise.resolve().then(this.#makeRenderer).catch(async error => {
          await response.body.cancel().catch(() => {});
          throw error;
        });
        this.#renderer?.dispose?.();
        this.#renderer = renderer;
        this.#epoch = epoch;
      }
      for await (const frame of readRecords(response.body)) {
        if (this.#renderer.accept(frame) === "resync") {
          this.#renderer.dispose?.();
          this.#renderer = undefined;
          return "resync";
        }
      }
      return "disconnected";
    } finally {
      this.#connecting = false;
    }
  }
}
