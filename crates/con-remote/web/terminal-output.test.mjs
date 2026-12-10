import assert from "node:assert/strict";
import test from "node:test";
import { CHECKPOINT, OUTPUT, SurfaceStream, encodeRecord, readRecords } from "./records.mjs";
import { TerminalOutput } from "./terminal-output.mjs";

function body(chunks) {
  return new ReadableStream({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(chunk);
      controller.close();
    },
  });
}

const encode = (kind, sequence, byte) => encodeRecord(kind, sequence, Uint8Array.of(byte));

test("framing tolerates arbitrary fragmentation and coalescing", async () => {
  const frames = [encode(CHECKPOINT, 1n, 7), encode(OUTPUT, 2n, 9)];
  const wire = Uint8Array.from(frames.flatMap(frame => [...frame]));
  for (let split = 0; split <= wire.length; split++) {
    const decoded = [];
    for await (const frame of readRecords(body([wire.subarray(0, split), wire.subarray(split)]))) {
      decoded.push(frame);
    }
    assert.deepEqual(decoded, frames, `split at ${split}`);
  }
  await assert.rejects(async () => {
    for await (const _ of readRecords(body([wire.subarray(0, -1)]))) {}
  }, /Interrupted/);
  const oversized = frames[0].slice();
  new DataView(oversized.buffer).setUint32(4, 0xffffffff);
  await assert.rejects(async () => {
    for await (const _ of readRecords(body([oversized]))) {}
  }, /Invalid terminal record header/);
});

test("a reconnect sends the applied cursor and resets on a new epoch", async () => {
  const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
  const epoch = "0282066d-f111-4b31-8f22-6c148e1b7179";
  const next = "b0c99602-014d-4691-b9e5-d5f319c0fac5";
  const seen = [];
  const epochs = [];
  const output = new TerminalOutput(surface, () => new SurfaceStream(
    snapshot => seen.push(["snapshot", ...snapshot]),
    data => seen.push(["data", ...data]),
    () => assert.fail("unexpected resize"),
  ), epoch => epochs.push(epoch));
  const connect = (id, expected, frames) => output.connect({
    fetchImpl: async (path, options) => {
      assert.equal(path, `/api/surfaces/${surface}/output`);
      assert.equal(options.credentials, "same-origin");
      assert.equal(options.redirect, "error");
      assert.deepEqual(JSON.parse(options.body), { resume: expected });
      return new Response(body(frames), {
        headers: {
          "content-type": "application/vnd.con.terminal-records.v1",
          "con-terminal-epoch": id,
        },
      });
    },
  });
  assert.equal(await connect(epoch, null, [encode(CHECKPOINT, 4n, 7)]), "disconnected");
  assert.equal(await connect(epoch, { epoch, sequence: "4" }, [encode(OUTPUT, 5n, 8)]), "disconnected");
  assert.equal(await connect(next, { epoch, sequence: "5" }, [encode(CHECKPOINT, 1n, 9)]), "disconnected");
  assert.equal(await connect(next, { epoch: next, sequence: "1" }, [encode(OUTPUT, 3n, 0)]), "resync");
  assert.equal(await connect(next, null, [encode(CHECKPOINT, 3n, 10)]), "disconnected");
  assert.deepEqual(epochs, [epoch, next]);
  assert.deepEqual(seen, [["snapshot", 7], ["data", 8], ["snapshot", 9], ["snapshot", 10]]);
});

test("a binary WebSocket resumes without losing ordered frames while the renderer starts", async () => {
  const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
  const epoch = "0282066d-f111-4b31-8f22-6c148e1b7179";
  const received = [];
  let renderers = 0;
  const output = new TerminalOutput(surface, async () => {
    renderers++;
    await Promise.resolve();
    return new SurfaceStream(
      snapshot => received.push(["checkpoint", ...snapshot]),
      data => received.push(["output", ...data]),
      () => assert.fail("unexpected resize"),
    );
  });
  const ready = [];
  const connect = (expectedSearch, frames, cursor) => output.connectSocket({
    base: "https://con.example",
    onCaughtUp: () => ready.push(received.length),
    makeSocket(url, protocol) {
      assert.equal(url.href, `wss://con.example/api/surfaces/${surface}/stream?heartbeat=true${expectedSearch}`);
      assert.equal(protocol, "con-terminal-v1");
      const socket = { protocol, close() {} };
      queueMicrotask(() => {
        assert.equal(socket.binaryType, "arraybuffer");
        socket.onmessage({ data: JSON.stringify({ epoch }) });
        for (const frame of frames) socket.onmessage({ data: frame.buffer });
        socket.onmessage({ data: JSON.stringify({ ready: cursor }) });
        socket.onclose();
      });
      return socket;
    },
  });
  assert.equal(await connect("", [encode(CHECKPOINT, 1n, 10), encode(OUTPUT, 2n, 11)], "2"), "disconnected");
  assert.equal(await connect(`&epoch=${epoch}&sequence=2`, [], "2"), "disconnected");
  assert.equal(await connect(`&epoch=${epoch}&sequence=2`, [encode(OUTPUT, 3n, 12)], "3"), "disconnected");
  await assert.rejects(connect(`&epoch=${epoch}&sequence=3`, [], "4"), /replay is incomplete/);
  assert.equal(renderers, 1);
  assert.deepEqual(ready, [2, 2, 3]);
  assert.deepEqual(received, [["checkpoint", 10], ["output", 11], ["output", 12]]);
});

test("hidden tabs and cached pages release their sockets and resume once visible", async () => {
  const { followVisibleOutput } = await import("./terminal-output.mjs");
  const visibility = Object.assign(new EventTarget(), { hidden: true });
  const page = new EventTarget();
  const session = new AbortController();
  const attempts = [];
  const loop = followVisibleOutput({
    visibility, page, signal: session.signal,
    onRetry: () => assert.fail("lifecycle suspension must not report an error"),
    connect: ({ signal }) => {
      attempts.push(signal);
      return new Promise(resolve => signal.addEventListener("abort", resolve, { once: true }));
    },
  });
  const tick = () => new Promise(resolve => setImmediate(resolve));
  const notify = name => visibility.dispatchEvent(new Event(name));
  await tick();
  assert.equal(attempts.length, 0);
  visibility.hidden = false;
  notify("visibilitychange");
  await tick();
  assert.equal(attempts.length, 1);
  visibility.hidden = true;
  notify("visibilitychange");
  assert.equal(attempts[0].aborted, true);
  page.dispatchEvent(new Event("pagehide"));
  visibility.hidden = false;
  notify("visibilitychange");
  await tick();
  assert.equal(attempts.length, 1);
  page.dispatchEvent(new Event("pageshow"));
  await tick();
  assert.equal(attempts.length, 2);
  page.dispatchEvent(new Event("pageshow"));
  await tick();
  assert.equal(attempts.length, 2);
  session.abort();
  await loop;
  assert.equal(attempts[1].aborted, true);
});

test("network recovery skips backoff without replacing a healthy stream", async () => {
  const { followVisibleOutput } = await import("./terminal-output.mjs");
  const visibility = Object.assign(new EventTarget(), { hidden: false });
  const page = new EventTarget();
  const session = new AbortController();
  const attempts = [];
  const loop = followVisibleOutput({
    visibility, page, signal: session.signal, onRetry: () => {},
    connect: async ({ signal }) => {
      attempts.push(signal);
      if (attempts.length === 1) throw new Error("Offline");
      await new Promise(resolve => signal.addEventListener("abort", resolve, { once: true }));
    },
  });
  const tick = () => new Promise(resolve => setImmediate(resolve));
  await tick();
  assert.equal(attempts.length, 1);
  page.dispatchEvent(new Event("online"));
  await tick();
  assert.equal(attempts.length, 2);
  page.dispatchEvent(new Event("online"));
  await tick();
  assert.equal(attempts.length, 2);
  assert.equal(attempts[1].aborted, false);
  session.abort();
  await loop;
});

test("socket input acknowledgments match the lease and sequence, even across takeover", async () => {
  const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
  const epoch = "0282066d-f111-4b31-8f22-6c148e1b7179";
  const leases = [epoch, "b0c99602-014d-4691-b9e5-d5f319c0fac5"];
  const sent = [];
  const socket = { protocol: "con-terminal-v1", readyState: 1, bufferedAmount: 0, close() {},
    send(packet) { sent.push(packet); },
  };
  let ready;
  const caughtUp = new Promise(resolve => { ready = resolve; });
  const output = new TerminalOutput(surface, () => new SurfaceStream(() => {}, () => {}, () => {}));
  const connection = output.connectSocket({
    base: "https://con.example", makeSocket: () => socket, onCaughtUp: ready,
  });
  const emit = data => socket.onmessage({ data });
  emit(JSON.stringify({ epoch, input: true, heartbeat: true }));
  emit(encode(CHECKPOINT, 1n, 7).buffer);
  emit(JSON.stringify({ ready: "1" }));
  const sendInput = await caughtUp;
  const packet = lease => JSON.stringify({ lease_id: lease, sequence: "1", input: { kind: "text", text: "a" } });
  const old = sendInput(packet(leases[0]));
  const current = sendInput(packet(leases[1]));
  assert.equal(sendInput(packet(leases[1])), current, "same pending packet shares its confirmation");
  assert.equal(sent.length, 2);
  const ack = lease => ({ lease_id: lease, sequence: "1", status: 200, result: "applied" });
  emit('{"heartbeat":true}');
  for (const lease of leases) emit(JSON.stringify({ input_ack: ack(lease) }));
  assert.deepEqual(await old, ack(leases[0]));
  assert.deepEqual(await current, ack(leases[1]));
  socket.onclose();
  assert.equal(await connection, "disconnected");
});

test("native foreground replaces a silent socket without a visibility transition", async () => {
  const { followVisibleOutput } = await import("./terminal-output.mjs");
  const page = new EventTarget();
  const visibility = Object.assign(new EventTarget(), { hidden: false });
  const session = new AbortController();
  const attempts = [];
  const tick = () => new Promise(resolve => setImmediate(resolve));
  const loop = followVisibleOutput({
    visibility, page, signal: session.signal,
    onRetry: () => assert.fail("a foreground restart is not an outage"),
    connect: ({ signal }) => {
      attempts.push(signal);
      return new Promise(resolve => signal.addEventListener("abort", resolve, { once: true }));
    },
  });
  await tick();
  assert.equal(attempts.length, 1);
  page.dispatchEvent(new Event("con-terminal-resume"));
  await tick();
  assert.equal(attempts.length, 2);
  assert(attempts[0].aborted);
  assert(!attempts[1].aborted);
  session.abort();
  await loop;
});
