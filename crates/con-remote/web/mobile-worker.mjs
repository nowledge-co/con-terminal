// Notifications deliberately contain a state and a surface ID, never terminal
// output, directory paths, agent names, or pairing material.
const messages = Object.freeze({
  attention: "A terminal needs your attention",
  finished: "A terminal has finished",
});
const surfaceId = /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/;

function validSurface(value) {
  return typeof value === "string" && surfaceId.test(value);
}

self.addEventListener("push", event => {
  event.waitUntil((async () => {
    let payload;
    try {
      payload = event.data?.json();
    } catch {
      // An empty or invalid payload cannot direct the client to a surface.
    }
    const surface = validSurface(payload?.surface) ? payload.surface : undefined;
    const title = surface && Object.hasOwn(messages, payload.kind) ? messages[payload.kind] : "con";
    await self.registration.showNotification(title, {
      icon: "/assets/icon-192.png",
      tag: surface ? `terminal-${surface}` : "con",
      data: { surface },
    });
  })());
});

self.addEventListener("notificationclick", event => {
  event.notification.close();
  const surface = event.notification.data?.surface;
  const url = new URL("/", self.location.origin);
  if (validSurface(surface)) url.hash = new URLSearchParams({ surface }).toString();
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    const client = windows.find(client => {
      const candidate = new URL(client.url);
      return candidate.origin === url.origin && candidate.pathname === "/";
    });
    if (!client) {
      await self.clients.openWindow(url.href);
      return;
    }
    if (validSurface(surface)) client.postMessage({ type: "open-surface", surface });
    await client.focus();
  })());
});
