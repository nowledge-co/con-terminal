import { readRecords } from "./records.mjs";

const socketProtocol = "con-terminal-v1";
const maxQueuedBytes = 5 * 1024 * 1024;
const connectDeadline = 10_000;
const inputDeadline = 8_000;
const heartbeatDeadline = 30_000;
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
  #onEpoch;
  #epoch;
  #connecting = false;

  constructor(surface, makeRenderer, onEpoch) {
    if (!uuid.test(surface)) throw new TypeError("Invalid terminal surface");
    this.#surface = surface;
    this.#makeRenderer = makeRenderer;
    this.#onEpoch = onEpoch;
  }

  async connectSocket({
    signal, onCaughtUp, base = location.href, makeSocket = (url, protocol) => new WebSocket(url, protocol),
  } = {}) {
    if (this.#connecting) throw new Error("Terminal output is already connected");
    signal?.throwIfAborted();
    this.#connecting = true;
    try {
      const url = new URL(`/api/surfaces/${this.#surface}/stream`, base);
      url.searchParams.set("heartbeat", "true");
      url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
      const sequence = this.#renderer?.sequence;
      if (sequence && this.#epoch) {
        url.searchParams.set("epoch", this.#epoch);
        url.searchParams.set("sequence", sequence.toString());
      }
      const socket = makeSocket(url, socketProtocol);
      socket.binaryType = "arraybuffer";

      return await new Promise((resolve, reject) => {
        let done = false;
        let receivedHello = false;
        let receivedReady = false;
        let acceptsInput = false;
        let heartbeat = false;
        let heartbeatTimer;
        const inputReplies = new Map();
        let bytesQueued = 0;
        let apply = Promise.resolve();
        const finish = (result, error) => {
          if (done) return;
          done = true;
          clearTimeout(deadline);
          clearTimeout(heartbeatTimer);
          for (const { reject, timer } of inputReplies.values()) {
            clearTimeout(timer);
            reject(new Error("Terminal input confirmation interrupted"));
          }
          inputReplies.clear();
          signal?.removeEventListener("abort", abort);
          socket.onmessage = socket.onclose = socket.onerror = null;
          socket.close();
          if (error) reject(error);
          else resolve(result);
        };
        const fail = message => finish(undefined, new Error(message));
        const sendInput = packet => {
          if (done || socket.readyState !== WebSocket.OPEN || socket.bufferedAmount > 256 * 1024) {
            finish("disconnected");
            return Promise.reject(new Error("Terminal connection is unavailable for input"));
          }
          const { lease_id: lease, sequence } = JSON.parse(packet);
          const key = `${lease}/${sequence}`;
          const previous = inputReplies.get(key);
          if (previous) return previous.promise;
          const reply = {};
          reply.promise = new Promise((resolve, reject) => Object.assign(reply, { resolve, reject }));
          reply.timer = setTimeout(() => finish("disconnected"), inputDeadline);
          inputReplies.set(key, reply);
          try { socket.send(packet); }
          catch { finish("disconnected"); }
          return reply.promise;
        };
        const abort = () => finish("disconnected");
        const deadline = setTimeout(() => fail("Terminal stream timed out"), connectDeadline);
        signal?.addEventListener("abort", abort, { once: true });
        const renewHeartbeat = () => {
          if (!heartbeat) return;
          clearTimeout(heartbeatTimer);
          heartbeatTimer = setTimeout(() => fail("Terminal stream stopped responding"), heartbeatDeadline);
        };
        socket.onmessage = ({ data }) => {
          if (done) return;
          if (!receivedHello) {
            try {
              if (socket.protocol !== socketProtocol || typeof data !== "string" || data.length > 128) {
                throw new Error("Invalid terminal stream handshake");
              }
              const { epoch, input, heartbeat: supported } = JSON.parse(data);
              heartbeat = supported === true;
              acceptsInput = input === true;
              if (!uuid.test(epoch ?? "")) throw new Error("Invalid terminal epoch");
              receivedHello = true;
              apply = this.#prepareRenderer(epoch, () => !done);
              void apply.catch(error => finish(undefined, error));
            } catch (error) {
              finish(undefined, error);
            }
            return;
          }
          if (typeof data === "string" && !receivedReady && data.length <= 64) {
            receivedReady = true;
            apply = apply.then(() => {
              if (done) return;
              const { ready } = JSON.parse(data);
              const applied = this.#renderer.sequence;
              if (!applied || ready !== applied.toString()) throw new Error("Terminal replay is incomplete");
              clearTimeout(deadline);
              renewHeartbeat();
              onCaughtUp?.(acceptsInput ? sendInput : undefined);
            });
            void apply.catch(error => finish(undefined, error));
            return;
          }
          if (receivedReady) renewHeartbeat();
          if (heartbeat && receivedReady && data === '{"heartbeat":true}') return;
          if (acceptsInput && receivedReady && typeof data === "string" && data.length <= 160) {
            try {
              const { input_ack: ack } = JSON.parse(data);
              const key = `${ack?.lease_id}/${ack?.sequence}`;
              const pending = inputReplies.get(key);
              if (!pending || !Number.isInteger(ack.status)) throw new Error("Invalid input acknowledgment");
              inputReplies.delete(key);
              clearTimeout(pending.timer);
              pending.resolve(ack);
              // Reattach before retrying. Later packets on this stream may
              // have been rejected because the failed sequence did not apply.
              if (ack.status !== 200) finish("disconnected");
            } catch (error) {
              finish(undefined, error);
            }
            return;
          }
          if (!(data instanceof ArrayBuffer) || !data.byteLength) {
            fail("Invalid terminal stream record");
            return;
          }
          bytesQueued += data.byteLength;
          if (bytesQueued > maxQueuedBytes) {
            finish("disconnected");
            return;
          }
          apply = apply.then(() => {
            bytesQueued -= data.byteLength;
            if (done) return;
            if (this.#renderer.accept(new Uint8Array(data)) === "resync") {
              this.#renderer.dispose?.();
              this.#renderer = undefined;
              finish("resync");
            }
          });
          void apply.catch(error => finish(undefined, error));
        };
        socket.onclose = () => {
          if (!receivedHello) {
            fail("Terminal stream could not open");
            return;
          }
          void apply.then(() => finish("disconnected"), error => finish(undefined, error));
        };
        socket.onerror = () => fail("Terminal stream disconnected");
      });
    } finally {
      this.#connecting = false;
    }
  }

  async #prepareRenderer(epoch, active = () => true) {
    if (epoch === this.#epoch && this.#renderer) return;
    const renderer = await this.#makeRenderer();
    if (!active()) {
      renderer.dispose?.();
      return;
    }
    this.#renderer?.dispose?.();
    this.#renderer = renderer;
    if (this.#epoch !== epoch) {
      this.#epoch = epoch;
      this.#onEpoch?.(epoch);
    }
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
      await this.#prepareRenderer(epoch).catch(async error => {
        await response.body.cancel().catch(() => {});
        throw error;
      });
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


// Release the socket while a browser tab is hidden or in the back/forward
// cache. Keep the TerminalOutput instance so its renderer and cursor survive.
export async function followVisibleOutput({
  connect, signal, onRetry, visibility = document, page = window,
}) {
  let inPageCache = false;
  const visible = () => !visibility.hidden && !inPageCache;
  const events = new AbortController();
  let attempt;
  let wake;
  let delay = 200;
  const change = () => {
    if (!visible() || signal.aborted) {
      delay = 200;
      attempt?.abort();
    }
    wake?.();
  };
  const hide = () => { inPageCache = true; change(); };
  const show = () => { inPageCache = false; change(); };
  visibility.addEventListener("visibilitychange", change, { signal: events.signal });
  page.addEventListener("pagehide", hide, { signal: events.signal });
  page.addEventListener("pageshow", show, { signal: events.signal });
  page.addEventListener("online", () => { delay = 200; }, { signal: events.signal });
  // A WKWebView can return from suspension without changing document.hidden.
  // Replace the transport even if it still appears open. Replay resumes from
  // the existing renderer's cursor and keeps the input lease in scope.
  page.addEventListener("con-terminal-resume", () => {
    delay = 200;
    attempt?.abort();
    wake?.();
  }, { signal: events.signal });
  signal.addEventListener("abort", change, { signal: events.signal });
  try {
    while (!signal.aborted) {
      if (!visible()) {
        await new Promise(resolve => { wake = resolve; });
        wake = undefined;
        continue;
      }
      attempt = new AbortController();
      try {
        await connect({ signal: attempt.signal });
        delay = 200;
      } catch {
        if (!attempt.signal.aborted) {
          onRetry(delay === 200);
          delay = Math.min(delay * 2, 5000);
        }
      }
      if (!attempt.signal.aborted) await reconnectDelay(delay, attempt.signal, page);
    }
  } finally {
    events.abort();
  }
}

function reconnectDelay(delay, signal, page) {
  return new Promise(resolve => {
    const timer = setTimeout(settle, delay);
    signal.addEventListener("abort", settle, { once: true });
    page.addEventListener("online", settle, { once: true });
    function settle() {
      clearTimeout(timer);
      signal.removeEventListener("abort", settle);
      page.removeEventListener("online", settle);
      resolve();
    }
  });
}
