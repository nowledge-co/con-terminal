import assert from "node:assert/strict";
import test from "node:test";

const surface = "810ac448-f356-40ec-a1ac-912dc0c89ce1";
const handlers = new Map();
const notices = [];
const opened = [];
const messages = [];
let clients = [];
let focused = false;
globalThis.self = {
  location: new URL("https://con.example/mobile-worker.mjs"),
  addEventListener: (type, handler) => handlers.set(type, handler),
  registration: { showNotification: async (...args) => notices.push(args) },
  clients: {
    matchAll: async () => clients,
    openWindow: async url => opened.push(url),
  },
};
await import("./mobile-worker.mjs");

async function dispatch(type, fields) {
  let lifetime;
  handlers.get(type)({ ...fields, waitUntil: task => { lifetime = task; } });
  await lifetime;
}

test("notification text contains only an approved status label", async () => {
  await dispatch("push", { data: { json: () => ({
    surface, kind: "attention", body: "private transcript", title: "private project",
  }) } });
  assert.deepEqual(notices.at(-1), [
    "A terminal needs your attention",
    { icon: "/assets/icon-192.png", tag: `terminal-${surface}`, data: { surface } },
  ]);
  await dispatch("push", { data: { json: () => ({
    surface: "https://untrusted.example/", kind: "constructor",
  }) } });
  assert.equal(notices.at(-1)[0], "con");
  assert.equal(notices.at(-1)[1].data.surface, undefined);
});

test("click routes to a surface without reloading an existing session", async () => {
  let closed = false;
  const notification = { data: { surface }, close: () => { closed = true; } };
  clients = [{
    url: "https://con.example/",
    postMessage: message => messages.push(message),
    focus: async () => { focused = true; },
  }];
  await dispatch("notificationclick", { notification });
  assert.ok(closed && focused);
  assert.deepEqual(messages, [{ type: "open-surface", surface }]);
  assert.deepEqual(opened, []);
  clients = [];
  await dispatch("notificationclick", { notification });
  assert.deepEqual(opened, [`https://con.example/#surface=${surface}`]);
  notification.data.surface = "https://untrusted.example/";
  await dispatch("notificationclick", { notification });
  assert.equal(opened.at(-1), "https://con.example/");
});
