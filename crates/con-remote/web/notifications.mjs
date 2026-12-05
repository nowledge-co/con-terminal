const route = "/api/notifications";

function request(path, method = "POST", body) {
  return fetch(route + path, {
    method,
    credentials: "same-origin",
    redirect: "error",
    ...(body && { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
  });
}

export function bindNotifications(panel, button, detail, fragment = new URLSearchParams()) {
  const supported = "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
  const native = fragment.get("ios") === "1";
  const pendingKey = "con.native-push.pending";
  let ticket = native ? fragment.get("ticket") : null;
  const nonce = fragment.get("challenge");
  fragment.delete("ticket");
  fragment.delete("challenge");
  let registration;
  let key;
  let subscribed = false;
  let generation = 0;

  function render(message) {
    button.textContent = subscribed ? "Turn off" : "Turn on";
    detail.textContent = message ?? (subscribed ? "On for this device" : "Terminal activity on this device");
  }

  async function prepare() {
    const attempt = ++generation;
    try {
      const response = await request("/status");
      if (!response.ok) return;
      const status = await response.json();
      if (generation !== attempt || !status.application_server_key) return;
      panel.hidden = false;
      if (native) {
        subscribed = Boolean(status.native);
        if (ticket) {
          // Only this browser's recent, explicit opt-in can complete enrollment.
          // A link received from someone else's phone must never subscribe their device.
          let pending;
          try { pending = JSON.parse(localStorage.getItem(pendingKey)); } catch {}
          if (pending?.nonce === nonce && pending.expires > Date.now()) {
            const response = await request("/native", "POST", { ticket });
            if (attempt !== generation) return;
            if (!response.ok) throw new Error();
            subscribed = true;
            localStorage.removeItem(pendingKey);
          }
          ticket = null;
        }
        button.hidden = false;
        render(subscribed ? "On for this iPhone or iPad" : "Receive alerts from this desktop");
        return;
      }
      if (!supported) {
        detail.textContent = /iPhone|iPad|iPod/.test(navigator.userAgent)
          || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1)
          ? "Open con from the Home Screen to enable alerts."
          : "This browser does not support notifications.";
        return;
      }
      if (Notification.permission === "denied") {
        detail.textContent = "Allow notifications in your browser or device settings.";
        return;
      }
      await navigator.serviceWorker.register("/mobile-worker.mjs", { type: "module" });
      const ready = await navigator.serviceWorker.ready;
      if (generation !== attempt) return;
      const raw = status.application_server_key.replace(/-/g, "+").replace(/_/g, "/");
      const nextKey = Uint8Array.from(atob(raw), character => character.charCodeAt(0));
      const local = await ready.pushManager.getSubscription();
      const previousKey = new Uint8Array(local?.options.applicationServerKey ?? []);
      const keyChanged = local && (nextKey.length !== previousKey.length
        || nextKey.some((byte, index) => byte !== previousKey[index]));
      // Reset a stale subscription before enabling the button so the next
      // subscribe call still runs with the user's gesture.
      if (keyChanged) await local.unsubscribe();
      if (generation !== attempt) return;
      key = nextKey;
      registration = ready;
      subscribed = Boolean(status.subscribed && local && !keyChanged);
      render();
      button.hidden = false;
    } catch {
      if (generation === attempt && !panel.hidden) render("Notifications are temporarily unavailable.");
    }
  }

  button.addEventListener("click", async () => {
    if (!native && (!registration || !key)) return;
    const attempt = generation;
    button.disabled = true;
    try {
      if (subscribed) {
        const response = await request("/subscription", "DELETE");
        if (!response.ok) throw new Error();
        // Removing the host grant is authoritative. A failed local cleanup
        // can reuse the same browser subscription next time the user opts in.
        if (attempt === generation) subscribed = false;
        if (registration) try { await (await registration.pushManager.getSubscription())?.unsubscribe(); } catch {}
      } else if (native) {
        const nonce = crypto.randomUUID();
        localStorage.setItem(pendingKey, JSON.stringify({nonce, expires:Date.now()+10*60_000}));
        const enroll = new URL("con-mobile://notifications");
        enroll.searchParams.set("origin", location.origin);
        enroll.searchParams.set("challenge", nonce);
        location.assign(enroll.href);
        render("Continue in the con app to enable alerts.");
        return;
      } else {
        // Invoke subscribe in the click handler before any await, as required
        // by WebKit's user activation policy.
        const subscription = await registration.pushManager.subscribe({
          userVisibleOnly: true,
          applicationServerKey: key,
        });
        if (attempt !== generation) return;
        const response = await request("/subscription", "POST", subscription.toJSON());
        if (!response.ok) throw new Error();
        if (attempt === generation) subscribed = true;
      }
      if (attempt === generation) render();
    } catch {
      if (attempt === generation) {
        render(!native && Notification.permission === "denied"
          ? "Allow notifications in your browser or device settings."
          : "Could not change notifications. Try again.");
      }
    } finally {
      button.disabled = false;
    }
  });

  return {
    prepare,
    reset() {
      ++generation;
      registration = key = undefined;
      subscribed = false;
      panel.hidden = button.hidden = true;
    },
  };
}
