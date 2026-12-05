import assert from "node:assert/strict";
import test from "node:test";
import { bindNotifications } from "./notifications.mjs";

test("notification settings require a current browser subscription and respect explicit opt-in and removal", async () => {
  const requests = [];
  let click;
  const panel = { hidden: true };
  const button = { hidden: true, addEventListener: (_, listener) => { click = listener; } };
  const detail = {};
  const subscription = {
    toJSON: () => ({ endpoint: "fixture" }),
    unsubscribe: async () => { requests.push("browser unsubscribe"); },
  };
  let local;
  let saved = true;
  const manager = {
    getSubscription: async () => local,
    subscribe: async options => {
      assert.equal(options.userVisibleOnly, true);
      assert.deepEqual([...options.applicationServerKey], [4, 255]);
      requests.push("browser subscribe");
      local = subscription;
      return subscription;
    },
  };
  globalThis.window = { PushManager: manager, Notification: {} };
  globalThis.Notification = { permission: "default" };
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: {
    serviceWorker: { register: async () => {}, ready: Promise.resolve({ pushManager: manager }) },
  } });
  globalThis.fetch = async (path, options) => {
    requests.push([path, options.method, options.body]);
    if (path.endsWith("/status")) {
      return Response.json({ application_server_key: "BP8", subscribed: saved });
    }
    return new Response(null, { status: 204 });
  };

  const settings = bindNotifications(panel, button, detail);
  await settings.prepare();
  assert.deepEqual(requests, [["/api/notifications/status", "POST", undefined]]);
  assert.equal(panel.hidden, false);
  assert.equal(button.hidden, false);
  assert.equal(button.textContent, "Turn on");
  const enabling = click();
  assert.equal(requests.at(-1), "browser subscribe");
  await enabling;
  assert.deepEqual(requests.at(-1), [
    "/api/notifications/subscription", "POST", '{"endpoint":"fixture"}',
  ]);
  assert.equal(button.textContent, "Turn off");
  await click();
  assert.deepEqual(requests.slice(-2), [
    ["/api/notifications/subscription", "DELETE", undefined], "browser unsubscribe",
  ]);
  assert.equal(button.textContent, "Turn on");
  settings.reset();
  assert.equal(panel.hidden, true);
  assert.equal(button.hidden, true);
  saved = true;
  local = { ...subscription, options: { applicationServerKey: Uint8Array.of(1, 2) } };
  await settings.prepare();
  assert.equal(requests.at(-1), "browser unsubscribe");
  assert.equal(button.textContent, "Turn on");

  settings.reset();
  globalThis.Notification.permission = "denied";
  await settings.prepare();
  assert.match(detail.textContent, /Allow notifications/);
  assert.equal(button.hidden, true);
});
