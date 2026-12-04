import { openCanvasTerminal } from "./canvas-terminal.mjs";
import { TerminalControl } from "./terminal-control.mjs";
import { bindTerminalInput } from "./terminal-input.mjs";
import { OutputRequestError, TerminalOutput } from "./terminal-output.mjs";
import { findSurface, readWorkspace } from "./workspace.mjs";

const ui = Object.fromEntries([
  "workspace", "setup", "connection", "sessions-toggle", "session-list", "refresh",
  "tree", "terminal", "terminal-title", "terminal-location", "fit", "screen",
  "screen-message", "terminal-canvas", "control-bar", "take-control", "composer",
  "input", "input-notice", "retry-input", "drafts", "draft-text", "pair-form",
  "code", "pair-button", "pair-error",
].map(id => [id, document.getElementById(id)]));
const screen = ui.screen;
const canvas = ui["terminal-canvas"];
const storeKey = "con.remote.surface";
const keyboardBreakpoint = matchMedia("(min-width: 720px), (horizontal-viewport-segments: 2)");
const fragment = new URLSearchParams(location.hash.slice(1));
const pairingCode = fragment.get("pair");
let selectedId = fragment.get("surface");
if (pairingCode) {
  history.replaceState(null, "", location.pathname + location.search);
  ui.code.value = pairingCode;
}
try { selectedId ??= localStorage.getItem(storeKey); } catch { /* Storage can be disabled. */ }

let snapshot = { windows: [] };
let session;
let workspaceTask;
let wasm;
const retainedDrafts = new Map();

function connection(state, text) {
  ui.connection.dataset.state = state;
  ui.connection.textContent = text;
}

function screenMessage(text) {
  ui["screen-message"].textContent = text;
  ui["screen-message"].hidden = !text;
}

function rememberSelection(id) {
  selectedId = id;
  try { localStorage.setItem(storeKey, id); } catch { /* Selection still applies. */ }
}

function navigate(open, restoreFocus = false) {
  const show = open && !keyboardBreakpoint.matches;
  ui.workspace.toggleAttribute("data-navigating", show);
  ui["sessions-toggle"].setAttribute("aria-expanded", String(show));
  ui.terminal.inert = show;
  if (show) (ui.tree.querySelector('[aria-current="true"]') ?? ui.refresh).focus();
  if (restoreFocus) ui["sessions-toggle"].focus();
}

function drawTree() {
  const groups = [];
  for (const window of snapshot.windows) {
    const group = document.createElement("section");
    if (window.title && snapshot.windows.length > 1) {
      const heading = document.createElement("h3");
      heading.textContent = window.title;
      group.append(heading);
    }
    for (const tab of window.tabs) {
      if (tab.title && (window.tabs.length > 1 || tab.panes.some(pane => pane.surfaces.length > 1))) {
        const heading = document.createElement("h4");
        heading.textContent = tab.title;
        group.append(heading);
      }
      for (const pane of tab.panes) {
        for (const surface of pane.surfaces) {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "session";
          button.dataset.surface = surface.id;
          if (surface.id === selectedId) button.setAttribute("aria-current", "true");
          const icon = document.createElement("span");
          icon.className = "icon terminal-icon";
          icon.setAttribute("aria-hidden", "true");
          const title = document.createElement("span");
          title.textContent = surface.title || "Terminal";
          button.append(icon, title);
          group.append(button);
        }
      }
    }
    groups.push(group);
  }
  if (!groups.length) {
    const message = document.createElement("p");
    message.className = "notice";
    message.textContent = "No shared terminals";
    groups.push(message);
  }
  ui.tree.replaceChildren(...groups);
}

function setDrafts(id, pending) {
  const text = pending?.unsent.map(input => input.text).filter(Boolean).join("") ?? "";
  if (text) retainedDrafts.set(id, (retainedDrafts.get(id) ?? "") + text);
  if (session?.id === id) {
    ui["draft-text"].value = retainedDrafts.get(id) ?? "";
    ui.drafts.hidden = !ui["draft-text"].value;
    if (pending?.ambiguous) notice("The last input may have reached the terminal.");
  }
}

function notice(message) {
  ui["input-notice"].textContent = message;
  ui["input-notice"].hidden = !message;
}

function setControl(allowed, active) {
  ui["control-bar"].hidden = !allowed;
  ui["take-control"].hidden = active;
  ui.composer.hidden = !active;
}

async function send(current) {
  if (current !== session || !current.controlled) return;
  ui["retry-input"].hidden = true;
  const result = await current.control.flush({ signal: current.abort.signal });
  if (current !== session) return;
  if (result.state === "lease_lost" || result.state === "rejected") {
    current.controlled = false;
    setControl(current.canControl, false);
    notice(result.state === "rejected" ? "The desktop blocked this paste. The text is kept below." : "Remote control ended.");
    setDrafts(current.id, result.drafts);
  } else if (result.state === "unconfirmed") {
    notice("Waiting for input confirmation.");
    ui["retry-input"].hidden = false;
  } else {
    notice("");
  }
}

function enqueue(input) {
  const current = session;
  if (!current?.controlled || !current.control.enqueue(input)) {
    if (current && input.text) setDrafts(current.id, { unsent: [input] });
    notice("Input is on hold.");
    return;
  }
  void send(current);
}

function clearSession() {
  if (session) {
    const draft = ui.input.value;
    if (draft) setDrafts(session.id, { unsent: [{ text: draft }] });
    setDrafts(session.id, session.control.retire());
    session.abort.abort();
    session.renderer?.dispose();
    cancelAnimationFrame(session.paint);
  }
  session = undefined;
  canvas.hidden = true;
  canvas.width = canvas.height = 0;
  screen.style.removeProperty("background-color");
  ui.input.value = "";
  ui.fit.hidden = true;
  ui.drafts.hidden = true;
  ui["retry-input"].hidden = true;
  notice("");
  setControl(false, false);
}

function wasmBytes() {
  wasm ??= fetch("/assets/ghostty-vt.wasm").then(response => {
    if (!response.ok) throw new Error("Could not load the terminal engine");
    return response.arrayBuffer();
  }).catch(error => {
    wasm = undefined;
    throw error;
  });
  return wasm;
}

function pause(ms, signal) {
  return new Promise(resolve => {
    if (signal.aborted) return resolve();
    const timeout = setTimeout(settled, ms);
    signal.addEventListener("abort", settled, { once: true });
    function settled() {
      clearTimeout(timeout);
      signal.removeEventListener("abort", settled);
      resolve();
    }
  });
}

async function follow(current) {
  const { signal } = current.abort;
  const output = new TerminalOutput(current.id, async () => {
    const bytes = await wasmBytes();
    if (signal.aborted) throw new Error("Terminal closed");
    const mirror = await openCanvasTerminal(bytes, canvas, {
      cellWidth: 8, cellHeight: 17, baseline: 13, pixelRatio: devicePixelRatio, font: '14px "Menlo", "Consolas", ui-monospace, monospace',
    });
    if (signal.aborted) {
      mirror.dispose();
      throw new Error("Terminal closed");
    }
    current.renderer = mirror;
    return {
      get sequence() { return mirror.sequence; },
      accept(frame) {
        const result = mirror.accept(frame);
        if (result === "applied" && !current.paint) {
          current.paint = requestAnimationFrame(() => {
            current.paint = 0;
            if (signal.aborted || current.renderer !== mirror) return;
            mirror.paint();
            screen.style.backgroundColor = mirror.background;
            canvas.hidden = false;
            ui.fit.hidden = false;
            screenMessage("");
            connection("live", "Connected");
          });
        }
        return result;
      },
      dispose() {
        cancelAnimationFrame(current.paint);
        current.paint = 0;
        mirror.dispose();
      },
    };
  });
  let delay = 200;
  while (!signal.aborted) {
    try {
      await output.connect({ signal });
      delay = 200;
    } catch (error) {
      if (signal.aborted) return;
      if (error instanceof OutputRequestError && [401, 403, 404].includes(error.status)) {
        clearSession();
        screenMessage("This session is unavailable.");
        void refreshWorkspace();
        return;
      }
      delay = Math.min(delay * 2, 5000);
      connection("retry", "Reconnecting");
      if (canvas.hidden) screenMessage("Waiting for the terminal");
    }
    await pause(delay, signal);
  }
}

function showSurface(entry) {
  if (!entry) {
    clearSession();
    ui["terminal-title"].textContent = "Sessions";
    ui["terminal-location"].textContent = "";
    screenMessage(selectedId ? "This session is unavailable." : "No shared terminals");
    return;
  }
  const { surface, window, tab } = entry;
  ui["terminal-title"].textContent = surface.title || "Terminal";
  ui["terminal-location"].textContent = [window.title, tab.title]
    .filter(title => title && title !== surface.title).join(" / ");
  if (session?.id === surface.id) {
    session.canControl = surface.can_control;
    setControl(session.canControl, session.controlled && session.canControl);
    return;
  }
  clearSession();
  const current = {
    id: surface.id, canControl: surface.can_control, controlled: false,
    abort: new AbortController(), control: new TerminalControl(surface.id), paint: 0,
  };
  session = current;
  rememberSelection(current.id);
  setDrafts(current.id);
  screen.scrollTop = screen.scrollLeft = 0;
  screenMessage("Connecting to terminal");
  setControl(current.canControl, false);
  void follow(current);
}

async function refreshWorkspace({ retry = true } = {}) {
  if (workspaceTask) return workspaceTask;
  workspaceTask = (async () => {
    try {
      const result = await readWorkspace();
      if (result.status === 401 || result.status === 403) {
        clearSession();
        ui.setup.hidden = false;
        ui.workspace.hidden = true;
        ui["sessions-toggle"].hidden = true;
        connection("pair", "Pairing required");
        return;
      }
      if (!result.workspace) throw new Error("Workspace unavailable");
      const changed = JSON.stringify(snapshot) !== JSON.stringify(result.workspace);
      const wasClosed = ui.workspace.hidden;
      snapshot = result.workspace;
      ui.setup.hidden = true;
      ui.workspace.hidden = false;
      ui["sessions-toggle"].hidden = false;
      showSurface(findSurface(snapshot, selectedId));
      if (changed || wasClosed) drawTree();
      if (!session) connection("ready", "Connected");
    } catch {
      connection("retry", "Reconnecting");
      if (retry) setTimeout(() => void refreshWorkspace({ retry: false }), 1500);
    }
  })().finally(() => { workspaceTask = undefined; });
  return workspaceTask;
}

ui["sessions-toggle"].addEventListener("click", () => navigate(!ui.workspace.hasAttribute("data-navigating")));
keyboardBreakpoint.addEventListener("change", () => navigate(false));
ui.refresh.addEventListener("click", () => void refreshWorkspace());
ui.tree.addEventListener("click", event => {
  const id = event.target.closest("[data-surface]")?.dataset.surface;
  if (!id) return;
  showSurface(findSurface(snapshot, id));
  drawTree();
  navigate(false, !keyboardBreakpoint.matches);
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && ui.workspace.hasAttribute("data-navigating")) navigate(false, true);
});
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) void refreshWorkspace();
});
window.addEventListener("online", () => void refreshWorkspace());
setInterval(() => {
  if (!document.hidden && !ui.workspace.hidden) void refreshWorkspace();
}, 5000);
ui.fit.addEventListener("click", () => {
  const fitted = screen.toggleAttribute("data-fit");
  ui.fit.setAttribute("aria-pressed", String(fitted));
});
ui["retry-input"].addEventListener("click", () => { if (session) void send(session); });
ui["take-control"].addEventListener("click", async () => {
  const current = session;
  if (!current) return;
  ui["take-control"].disabled = true;
  const result = await current.control.takeControl({ signal: current.abort.signal });
  ui["take-control"].disabled = false;
  if (current !== session) return;
  current.controlled = result.state === "controlled";
  setControl(current.canControl, current.controlled);
  notice(current.controlled ? "" : "Control is unavailable. Try again.");
  setDrafts(current.id, result.drafts);
  if (current.controlled) ui.input.focus();
});
ui.composer.addEventListener("pointerdown", event => {
  if (event.target.closest("[data-key]")) event.preventDefault();
});
ui.composer.addEventListener("click", event => {
  const key = event.target.closest("[data-key]")?.dataset.key;
  if (key) terminalInput.sendKey(key);
});
const terminalInput = bindTerminalInput(ui.input, {
  onInput: enqueue,
  onRejected: text => {
    if (session) setDrafts(session.id, { unsent: [{ text }] });
    notice("This input was kept as a draft.");
  },
  onImage: () => notice("Image paste is unavailable for this session."),
});

ui["pair-form"].addEventListener("submit", async event => {
  event.preventDefault();
  ui["pair-button"].disabled = true;
  ui["pair-error"].hidden = true;
  try {
    const response = await fetch("/api/pair", {
      method: "POST", credentials: "same-origin", redirect: "error", cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code: ui.code.value.trim() }),
    });
    if (!response.ok) {
      ui["pair-error"].textContent = response.status === 403
        ? "This code has expired or was already used. Get a new code from the desktop."
        : "Pairing is temporarily unavailable. Try again.";
      ui["pair-error"].hidden = false;
      return;
    }
    ui.code.value = "";
    selectedId = fragment.get("surface");
    try { localStorage.removeItem(storeKey); } catch { /* Selection was reset. */ }
    await refreshWorkspace();
  } catch {
    ui["pair-error"].textContent = "The desktop could not be reached. Try again.";
    ui["pair-error"].hidden = false;
  } finally {
    ui["pair-button"].disabled = false;
  }
});
void refreshWorkspace();
