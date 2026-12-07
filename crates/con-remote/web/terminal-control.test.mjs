import assert from "node:assert/strict";
import test from "node:test";
import { TerminalControl } from "./terminal-control.mjs";

const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
const lease = "0282066d-f111-4b31-8f22-6c148e1b7179";

test("resend the same HTTP input packet after losing its confirmation", async () => {
  const sent = [];
  const epoch = "acc16dc3-94d6-4c1e-a9a7-92fdd80851e8";
  const control = new TerminalControl(surface, async (url, request) => {
    assert.equal(request.credentials, "same-origin");
    if (url.endsWith("/control")) {
      assert.equal(request.headers["Con-Output-Epoch"], epoch);
      return Response.json({ lease_id: lease });
    }
    sent.push(request.body);
    if (sent.length === 1) throw new Error("lost reply");
    return Response.json(sent.length === 2 ? "duplicate" : "applied");
  }, { epoch });

  assert.equal(control.enqueue({ kind: "key", key: "Enter" }), false);
  assert.equal((await control.takeControl()).state, "controlled");
  assert.equal(control.enqueue({ kind: "key", key: "Enter" }), true);
  assert.equal((await control.flush()).state, "unconfirmed");
  assert.equal(control.enqueue({ kind: "text", text: "你好" }), true);
  assert.equal((await control.flush()).state, "drained");
  assert.equal(sent.length, 3);
  assert.equal(sent[0], sent[1]);
  assert.equal(JSON.parse(sent[2]).sequence, "2");
});

test("losing control quarantines pending input and requires a new takeover", async () => {
  let sent = 0;
  const control = new TerminalControl(surface, async url => {
    if (url.endsWith("/control")) return Response.json({ lease_id: lease });
    sent++;
    return Response.json("lease_lost", { status: 409 });
  });
  const first = { kind: "key", key: "Enter" };
  const second = { kind: "text", text: "draft" };
  await control.takeControl();
  assert.ok(control.enqueue(first));
  assert.ok(control.enqueue(second));
  assert.deepEqual(await control.flush(), {
    state: "lease_lost",
    drafts: { ambiguous: first, unsent: [second] },
  });
  assert.equal(control.enqueue(first), false);
  assert.equal((await control.flush()).state, "drained");
  assert.equal(sent, 1);
});

test("a rejected paste is recoverable without being marked as sent", async () => {
  const control = new TerminalControl(surface, async url => {
    if (url.endsWith("/control")) return Response.json({ lease_id: lease });
    return new Response(null, { status: 422 });
  });
  const paste = { kind: "paste", text: "first\nsecond" };
  await control.takeControl();
  assert.ok(control.enqueue(paste));
  assert.deepEqual(await control.flush(), {
    state: "rejected",
    drafts: { ambiguous: null, unsent: [paste] },
  });
});

test("image bytes upload under the active lease and path insertion uses one ticket", async () => {
  const uploadId = "c79cc959-cae2-492b-b5eb-3a3345483f60";
  const file = new Blob([Uint8Array.of(1, 2, 3)], { type: "image/png" });
  const sent = [];
  const control = new TerminalControl(surface, async (url, request) => {
    if (url.endsWith("/control")) return Response.json({ lease_id: lease });
    if (url.endsWith("/images")) {
      assert.equal(request.headers["Con-Input-Lease"], lease);
      assert.equal(request.body, file);
      return Response.json({ upload_id: uploadId });
    }
    sent.push(request.body);
    if (sent.length === 1) throw new Error("lost acknowledgment");
    return Response.json("duplicate");
  });
  await control.takeControl();
  assert.deepEqual(await control.queueImage(file), { state: "queued", uploadId });
  assert.equal((await control.flush()).state, "unconfirmed");
  assert.deepEqual(await control.flush(), { state: "drained", uploads: [uploadId] });
  assert.equal(sent[0], sent[1]);
  assert.deepEqual(JSON.parse(sent[0]).input, { kind: "attachment", upload_id: uploadId });
});

test("live keys reach the wire in order even when the first confirmation is held", async () => {
  const control = new TerminalControl(surface, async url => {
    assert.ok(url.endsWith("/control"), "live input must avoid separate HTTP requests");
    return Response.json({ lease_id: lease });
  });
  await control.takeControl();
  const packets = [];
  const confirm = [];
  const sendInput = wire => new Promise(resolve => {
    packets.push(JSON.parse(wire));
    confirm.push(resolve);
  });
  control.enqueue({ kind: "text", text: "你好" });
  const drain = control.flush({ sendInput });
  await Promise.resolve();
  control.enqueue({ kind: "key", key: "Enter" });
  control.enqueue({ kind: "text", text: "next" });
  assert.equal(control.flush({ sendInput }), drain);
  assert.deepEqual(packets.map(packet => [packet.sequence, packet.input.kind]), [
    ["1", "text"], ["2", "key"], ["3", "text"],
  ]);
  confirm.forEach(resolve => resolve({ status: 200, result: "applied" }));
  assert.deepEqual(await drain, { state: "drained" });
});

test("a lost socket retries the same pipelined packets under the same lease", async () => {
  const control = new TerminalControl(surface, async () => Response.json({ lease_id: lease }));
  await control.takeControl();
  control.enqueue({ kind: "text", text: "a" });
  control.enqueue({ kind: "key", key: "Enter" });
  const first = [];
  const dropped = await control.flush({ sendInput: async packet => {
    first.push(packet);
    throw new Error("socket closed");
  } });
  assert.equal(dropped.state, "unconfirmed");
  const retried = [];
  const result = await control.flush({ sendInput: async packet => {
    retried.push(packet);
    return { status: 200, result: "duplicate" };
  } });
  assert.deepEqual(retried, first);
  assert.deepEqual(result, { state: "drained" });
});
