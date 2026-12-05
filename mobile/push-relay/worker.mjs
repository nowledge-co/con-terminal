// Production APNs only. The enrollment response travels through APNs, so possession
// of a device token alone never grants the caller permission to send terminal alerts.
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const uuid = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;
const capability = /^[A-Za-z0-9_-]{120,750}$/;
const address = "https://api.push.apple.com/3/device/";
const topic = "co.nowledge.terminal.mobile";
function encode(bytes) {
  return btoa(String.fromCharCode(...new Uint8Array(bytes)))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "");
}
function decode(text) {
  return Uint8Array.from(
    atob(text.replaceAll("-", "+").replaceAll("_", "/")),
    (c) => c.charCodeAt(0),
  );
}

async function sealKey(env) {
  return crypto.subtle.importKey(
    "raw",
    decode(env.RELAY_SEAL_KEY),
    "AES-GCM",
    false,
    ["encrypt", "decrypt"],
  );
}
async function seal(env, value) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const ciphertext = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv },
    await sealKey(env),
    encoder.encode(JSON.stringify(value)),
  );
  return encode(new Uint8Array([...iv, ...new Uint8Array(ciphertext)]));
}
async function open(key, ticket) {
  const bytes = decode(ticket);
  const value = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: bytes.slice(0, 12) },
    key,
    bytes.slice(12),
  );
  return JSON.parse(decoder.decode(value));
}
let cached;
async function providerToken(env, now) {
  if (cached?.kid === env.APNS_KEY_ID && cached.until > now)
    return cached.token;
  const key = await crypto.subtle.importKey(
    "pkcs8",
    decode(env.APNS_PRIVATE_KEY.replace(/-----[^-]+-----|\s/g, "")),
    { name: "ECDSA", namedCurve: "P-256" },
    false,
    ["sign"],
  );
  const body = [
    { alg: "ES256", kid: env.APNS_KEY_ID },
    { iss: env.APPLE_TEAM_ID, iat: now },
  ]
    .map((value) => encode(encoder.encode(JSON.stringify(value))))
    .join(".");
  const signature = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    key,
    encoder.encode(body),
  );
  const token = body + "." + encode(signature);
  cached = { kid: env.APNS_KEY_ID, until: now + 45 * 60, token };
  return token;
}
async function send(env, token, payload, collapse, now, dispatch) {
  const response = await dispatch(address + token, {
    method: "POST",
    redirect: "manual",
    signal: AbortSignal.timeout(8000),
    headers: {
      authorization: "bearer " + (await providerToken(env, now)),
      "apns-topic": topic,
      "apns-push-type": "alert",
      "apns-priority": "10",
      "apns-expiration": String(now + 120),
      "apns-collapse-id": collapse,
    },
    body: JSON.stringify(payload),
  });
  if (response.ok) return 204;
  const text = await response.text();
  let reason;
  try { reason = JSON.parse(text).reason; } catch {}

  if (
    response.status === 410 ||
    reason === "BadDeviceToken" ||
    reason === "DeviceTokenNotForTopic"
  )
    return 410;
  const known = ["ExpiredProviderToken", "InvalidProviderToken", "MissingProviderToken",
    "Forbidden", "TopicDisallowed", "BadTopic", "BadPath", "BadPriority",
    "TooManyProviderTokenUpdates", "TooManyRequests", "BadCertificateEnvironment",
    "InternalServerError", "ServiceUnavailable", "Shutdown"];
  const category = known.includes(reason) ? reason :
    /HTTP\/1|HTTP Version Not Supported/i.test(text) ? "http_version" : "other";
  console.warn("push-provider", response.status, category);
  return response.status === 429 ? 429 : 503;
}
async function allow(binding, key) {
  return (await binding.limit({ key })).success;
}
async function readJSON(request) {
  const reader = request.body?.getReader();
  if (!reader) return null;
  let bytes = 0;
  const parts = [];
  while (true) {
    const { value, done } = await reader.read();
    if (done) break;
    bytes += value.length;
    if (bytes > 2048) {
      await reader.cancel();
      return null;
    }
    parts.push(...value);
  }
  try {
    return JSON.parse(decoder.decode(new Uint8Array(parts)));
  } catch {
    return null;
  }
}
export async function handle(request, env, dispatch = fetch) {
  const path = new URL(request.url).pathname;
  if (request.method !== "POST" || !["/v1/enroll", "/v1/notify"].includes(path))
    return 404;
  if (!request.headers.get("content-type")?.startsWith("application/json"))
    return 415;
  const ip = request.headers.get("CF-Connecting-IP") ?? "unknown";
  if (!(await allow(env.SOURCE_LIMIT, ip))) return 429;
  const data = await readJSON(request);
  if (!data || typeof data !== "object") return 400;
  const now = Math.floor(Date.now() / 1000);
  if (path === "/v1/enroll") {
    if (
      typeof data.token !== "string" ||
      !/^(?:[0-9a-f]{2}){16,128}$/.test(data.token) ||
      typeof data.route !== "string" ||
      !uuid.test(data.route)
    )
      return 400;
    if (!(await allow(env.ENROLL_LIMIT, data.token))) return 429;
    const ticket = await seal(env, {
      token: data.token,
      route: data.route,
      until: now + 12 * 3600,
    });
    return send(
      env,
      data.token,
      {
        aps: {
          alert: {
            title: "con",
            body: "Tap to finish enabling terminal alerts.",
          },
        },
        route: data.route,
        ticket,
      },
      "enrollment",
      now,
      dispatch,
    );
  }
  if (
    typeof data.surface !== "string" ||
    !uuid.test(data.surface) ||
    !["finished", "attention"].includes(data.kind) ||
    typeof data.ticket !== "string" ||
    !capability.test(data.ticket)
  )
    return 400;
  const key = await sealKey(env);
  let client;
  try {
    client = await open(key, data.ticket);
  } catch {
    return 410;
  }
  if (client.until <= now) return 410;
  if (!(await allow(env.DELIVERY_LIMIT, client.token))) return 429;
  const body =
    data.kind === "finished"
      ? "A terminal has finished."
      : "A terminal needs your attention.";
  return send(
    env,
    client.token,
    {
      aps: { alert: { title: "con", body }, sound: "default" },
      route: client.route,
      surface: data.surface,
    },
    data.surface,
    now,
    dispatch,
  );
}
export default {
  async fetch(request, env) {
    try {
      return new Response(null, {
        status: await handle(request, env),
        headers: { "Cache-Control": "no-store" },
      });
    } catch (error) {
      const category = ["TimeoutError","AbortError","DataError","InvalidAccessError",
        "OperationError","InvalidCharacterError","TypeError","SyntaxError"].includes(error?.name)
        ? error.name : "other";
      console.warn("push-relay", category);
      return new Response(null, { status: 503 });
    }
  },
};
