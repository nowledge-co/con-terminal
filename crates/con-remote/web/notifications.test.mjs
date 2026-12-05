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

test("a native enrollment stays bound to the initiating browser and expires", async () => {
  Object.defineProperty(globalThis, "navigator", { configurable:true, value:{} });
  globalThis.window={};
  const storage=new Map(), requests=[];
  globalThis.localStorage={getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v),removeItem:k=>storage.delete(k)};
  let handoff;
  globalThis.location={origin:"https://desktop.example",assign:value=>{handoff=new URL(value);}};
  let saved=false;
  globalThis.fetch=async(path,options)=>{
    requests.push(path);
    if (path.endsWith("status")) return Response.json({application_server_key:"BP8",native:saved});
    if (path.endsWith("native")) {
      assert.deepEqual(JSON.parse(options.body),{ticket:"T".repeat(192)});saved=true;
    }
    if (options.method==="DELETE") saved=false;
    return new Response(null,{status:204});
  };
  let click;
  const button={addEventListener:(_,fn)=>click=fn},panel={},detail={};
  async function enter(extra) {
    const fragment = new URLSearchParams({ios:"1",...extra});
    const settings=bindNotifications(panel,button,detail,fragment);
    await settings.prepare();
    assert.equal(fragment.has("ticket"),false);
  }
  const ticket="T".repeat(192);
  await enter({challenge:crypto.randomUUID(),ticket});
  assert.equal(requests.includes("/api/notifications/native"),false);
  await click();
  assert.equal(handoff.searchParams.get("origin"),location.origin);
  const challenge=handoff.searchParams.get("challenge");
  await enter({challenge,ticket});
  assert.equal(button.textContent,"Turn off");
  assert.equal(storage.size,0);
  await click();
  assert.equal(saved,false);
  await enter({challenge,ticket});
  assert.equal(saved,false);
  storage.set("con.native-push.pending",JSON.stringify({nonce:challenge,expires:Date.now()-1}));
  await enter({challenge,ticket});
  assert.equal(saved,false);
});
