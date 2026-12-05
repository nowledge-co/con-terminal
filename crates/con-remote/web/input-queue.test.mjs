import assert from "node:assert/strict";
import { test } from "node:test";
import { InputQueue } from "./input-queue.mjs";

const first = "d573f158-c53c-43b5-820f-edc6536a7022";
const second = "a370be6c-ccb3-4877-8335-d7849a9fa4be";

test("retry preserves the exact packet and requires the matching acknowledgment", () => {
  const q = new InputQueue();
  q.useLease(first);
  q.add({ kind: "text", text: "你好" });
  q.add({ kind: "key", key: "Enter" });
  const firstPacket = q.next();
  assert.deepEqual(JSON.parse(firstPacket), {
    lease_id: first, sequence: "1", input: { kind: "text", text: "你好" },
  });
  assert.equal(q.useLease(first), null);
  assert.equal(q.next(), null);
  assert.equal(q.retry(), firstPacket);
  assert.equal(q.acknowledge(second, "1", "applied"), false);
  assert.equal(q.acknowledge(first, "1", "duplicate"), true);
  assert.equal(JSON.parse(q.next()).sequence, "2");
});

test("a new lease separates ambiguous input from unsent input without replay", () => {
  const q = new InputQueue();
  q.useLease(first);
  q.add({ kind: "key", key: "Enter" });
  q.next();
  q.add({ kind: "paste", text: "next" });
  assert.deepEqual(q.useLease(second), {
    ambiguous: { kind: "key", key: "Enter" },
    unsent: [{ kind: "paste", text: "next" }],
  });
  assert.equal(q.next(), null);
  assert.equal(q.retry(), null);
  assert.equal(q.acknowledge(first, "1", "applied"), false);
});

test("an unacknowledged stream cannot accumulate unbounded input", () => {
  const q = new InputQueue();
  assert.equal(q.add({ kind: "text", text: "x" }), false);
  q.useLease(first);
  for (let i = 0; i < 32; i++) assert.equal(q.add({ kind: "text", text: "x" }), true);
  assert.equal(q.add({ kind: "text", text: "x" }), false);
});

test("a slow acknowledgment batches only consecutive waiting text", () => {
  const q = new InputQueue();
  q.useLease(first);
  q.add({ kind: "text", text: "x" });
  const original = q.next();
  for (const text of "input你好") q.add({ kind: "text", text });
  q.add({ kind: "key", key: "Enter" });
  q.add({ kind: "text", text: "y" });
  assert.equal(q.retry(), original);
  q.acknowledge(first, "1", "duplicate");
  assert.deepEqual(JSON.parse(q.next()).input, { kind: "text", text: "input你好" });
  q.acknowledge(first, "2", "applied");
  assert.deepEqual(JSON.parse(q.next()).input, { kind: "key", key: "Enter" });
  q.acknowledge(first, "3", "applied");
  assert.deepEqual(JSON.parse(q.next()).input, { kind: "text", text: "y" });
});
