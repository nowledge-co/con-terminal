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
  const output = new TerminalOutput(surface, () => new SurfaceStream(
    snapshot => seen.push(["snapshot", ...snapshot]),
    data => seen.push(["data", ...data]),
    () => assert.fail("unexpected resize"),
  ));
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
  assert.deepEqual(seen, [["snapshot", 7], ["data", 8], ["snapshot", 9], ["snapshot", 10]]);
});
