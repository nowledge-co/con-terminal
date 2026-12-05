import test from "node:test";
import assert from "node:assert/strict";
import { handle } from "./worker.mjs";

test("APNs enrollment proves receipt, binds route, and limits subsequent delivery", async () => {
  const pair = await crypto.subtle.generateKey(
    { name: "ECDSA", namedCurve: "P-256" },
    true,
    ["sign", "verify"],
  );
  const allow = { limit: async () => ({ success: true }) };
  const env = {
    SOURCE_LIMIT: allow,
    ENROLL_LIMIT: allow,
    DELIVERY_LIMIT: allow,
    APPLE_TEAM_ID: "fixture",
    APNS_KEY_ID: "fixture",
    APNS_PRIVATE_KEY: Buffer.from(
      await crypto.subtle.exportKey("pkcs8", pair.privateKey),
    ).toString("base64"),
    RELAY_SEAL_KEY: Buffer.from(
      crypto.getRandomValues(new Uint8Array(32)),
    ).toString("base64"),
  };
  const token = "ab".repeat(32),
    route = crypto.randomUUID(),
    surface = crypto.randomUUID();
  const posts = [];
  const submit = (path, data) =>
    handle(
      new Request("https://con-push.nowledge.co/v1/" + path, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      }),
      env,
      async (url, init) => {
        assert.equal(url, "https://api.push.apple.com/3/device/" + token);
        assert.equal(init.redirect, "manual");
        assert.equal(init.headers["apns-topic"], "co.nowledge.terminal.mobile");
        posts.push(JSON.parse(init.body));
        return new Response(null, { status: 200 });
      },
    );
  assert.equal(await submit("enroll", { token: "no", route }), 400);
  assert.equal(await submit("enroll", { token, route }), 204);
  assert.equal(posts[0].route, route);
  const { ticket } = posts[0];
  assert.ok(!ticket.includes(token));
  assert.equal(
    await submit("notify", {
      ticket: "A".repeat(ticket.length),
      surface,
      kind: "attention",
    }),
    410,
  );
  assert.equal(
    await submit("notify", { ticket, surface, kind: "custom message" }),
    400,
  );
  assert.equal(
    await submit("notify", {
      ticket,
      surface,
      kind: "finished",
      route: crypto.randomUUID(),
    }),
    204,
  );
  assert.equal(posts[1].route, route);
  assert.equal(posts[1].surface, surface);
  env.DELIVERY_LIMIT = { limit: async () => ({ success: false }) };
  assert.equal(
    await submit("notify", { ticket, surface, kind: "finished" }),
    429,
  );
  assert.equal(posts.length, 2);
});
