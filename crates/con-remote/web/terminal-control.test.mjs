import assert from "node:assert/strict";
import test from "node:test";
import { TerminalControl } from "./terminal-control.mjs";

const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
const lease = "0282066d-f111-4b31-8f22-6c148e1b7179";

test("resend the same HTTP input packet after losing its confirmation", async () => {
  const sent = [];
  const control = new TerminalControl(surface, async (url, request) => {
    assert.equal(request.credentials, "same-origin");
    if (url.endsWith("/control")) return Response.json({ lease_id: lease });
    sent.push(request.body);
    if (sent.length === 1) throw new Error("lost reply");
    return Response.json(sent.length === 2 ? "duplicate" : "applied");
  });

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
