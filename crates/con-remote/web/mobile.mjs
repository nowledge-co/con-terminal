import { defaultTerminalThemes, openCanvasTerminal } from "./canvas-terminal.mjs";
import { TerminalControl } from "./terminal-control.mjs";
import { bindTerminalInput, inlineEditing, pasteRoute, readPaste } from "./terminal-input.mjs";
import { TerminalOutput, followVisibleOutput } from "./terminal-output.mjs";
import { bindNotifications } from "./notifications.mjs";
import { CHECKPOINT, VIEWPORT_CHECKPOINT, decodeRecord, readRecords } from "./records.mjs";
import { findSurface, readWorkspace, sessionTitle, surfaceCaption } from "./workspace.mjs";

const ui = Object.fromEntries([
  "new-terminal", "create-sheet", "create-context", "create-status", "workspace", "setup", "retry-connection", "pair-panel", "access-gate", "access-draft", "access-draft-text", "connection", "sessions-toggle", "session-list", "refresh",
  "masthead", "list-header", "terminal-header", "terminal-view", "tree", "terminal", "terminal-title", "terminal-location", "fit", "screen",
  "live-output", "history-rail", "scrollback-preview", "scrollback-thumb", "terminal-buffer", "view-options", "appearance-status", "appearance-current",
  "compose-text", "show-terminal-keys",
  "select-text", "text-selection", "selection-done", "selection-text", "selection-status", "selection-copy",
  "screen-message", "screen-message-text", "startup-title", "startup-detail", "startup-progress", "terminal-canvas", "control-bar", "composer",
  "appearance", "editable-draft", "draft-editor", "write-draft", "insert-draft", "draft-return",
  "input", "toggle-keyboard", "terminal-return", "keyboard-control", "terminal-paste", "input-feedback", "input-notice", "retry-input", "drafts", "saved-sheet", "draft-text", "pair-form",
  "code", "pair-button", "pair-error", "pair-title", "pair-intro",
  "pair-confirmation", "pair-number", "pair-cancel", "pair-entry", "pair-host", "pair-spoken", "pair-sessions", "pair-another",
  "choose-image", "image-file",
  "return-terminal", "open-settings", "mobile-settings", "keyboard-visibility",
  "current-panes", "pane-switcher", "pane-switcher-context", "pane-previews",
  "notifications", "notifications-toggle", "notifications-detail",
  "image-preview", "image-thumb", "image-name", "image-size", "image-insert", "image-remove",
].map(id => [id, document.getElementById(id)]));

const screen = ui.screen;
const localAssets = document.documentElement.hasAttribute("data-local-assets");
const buffer = ui["terminal-buffer"];
const deviceScheme = matchMedia("(prefers-color-scheme: dark)");
let session;
let terminalBackground;
const desktopThemes = new Map();
const themeLabels = new Map([
  ["system", "Device"], ["terminal", "Desktop terminal"], ["light", "Paper Light"], ["dark", "Flexoki Dark"],
]);
let themeRequest;
let savedAppearance;
let appearance = "system";
try { savedAppearance = localStorage.getItem("con.remote.appearance"); } catch { /* Optional. */ }
if (themeLabels.has(savedAppearance)) appearance = savedAppearance;

function terminalTheme() {
  return appearance === "terminal" ? undefined : desktopThemes.get(appearance) ?? document.documentElement.dataset.scheme;
}
function updateAppearance() {
  let scheme = deviceScheme.matches ? "dark" : "light";
  if (appearance === "light" || appearance === "dark") scheme = appearance;
  else if (desktopThemes.has(appearance)) scheme = desktopThemes.get(appearance).dark ? "dark" : "light";
  else if (appearance === "terminal" && terminalBackground) {
    const color = parseInt(terminalBackground.slice(1), 16);
    const brightness = .213 * (color >> 16) + .715 * ((color >> 8) & 255) + .072 * (color & 255);
    scheme = brightness < 128 ? "dark" : "light";
  }
  document.documentElement.dataset.scheme = scheme;
  session?.repaint?.();
}

const themeCards = new Map();
function colorHex(color) {
  return "#" + color.toString(16).padStart(6, "0");
}
function styleThemeSample(sample, theme) {
  for (const [role, color] of Object.entries({
    paper: theme.background, ink: theme.foreground, prompt: theme.ansi[2],
    branch: theme.ansi[6], change: theme.ansi[1], path: theme.ansi[4],
  })) sample.style.setProperty(`--sample-${role}`, colorHex(color));
}
function renderThemeSample(sample, theme) {
  sample.replaceChildren();
  sample.classList.toggle("theme-sample-desktop", !theme);
  if (theme) {
    styleThemeSample(sample, theme);
    const line = (className, text) => {
      const span = document.createElement("span");
      span.className = className;
      span.textContent = text;
      return span;
    };
    const location = line("sample-location", "~/con");
    location.append(line("sample-branch", "main"));
    const command = line("sample-command", "");
    command.append(line("sample-prompt", "❯"), "git diff");
    const diff = line("sample-diff", "app.rs");
    diff.append(line("sample-prompt", "+12"), line("sample-removed", "−3"));
    // Match the desktop picker’s normal and bright ANSI colors in index order.
    const palette = document.createElement("span");
    palette.className = "sample-palette";
    for (const color of theme.ansi) {
      const chip = document.createElement("span");
      chip.style.backgroundColor = colorHex(color);
      palette.append(chip);
    }
    sample.append(location, command, diff, palette);
  } else {
    const symbol = document.createElement("span");
    symbol.className = "icon setting-appearance";
    sample.append(symbol);
  }
}
function addThemeCard(value, title, theme) {
  const label = document.createElement("label");
  label.className = "theme-card";
  const radio = document.createElement("input");
  radio.type = "radio";
  radio.name = "terminal-theme";
  radio.value = value;
  const sample = document.createElement("span");
  sample.className = "theme-sample";
  sample.setAttribute("aria-hidden", "true");
  renderThemeSample(sample, theme);
  const name = document.createElement("span");
  name.className = "theme-name";
  name.textContent = title;
  const choice = document.createElement("span");
  choice.className = "theme-choice";
  name.append(choice);
  label.append(radio, sample, name);
  ui.appearance.append(label);
  themeCards.set(value, { radio, sample });
}
function syncThemePicker() {
  ui["appearance-current"].textContent = themeLabels.get(appearance);
  themeCards.get(appearance).radio.checked = true;
}
function deviceTheme() { return defaultTerminalThemes[deviceScheme.matches ? "dark" : "light"]; }
for (const [value, title] of themeLabels) {
  addThemeCard(value, title, value === "system" ? deviceTheme() : defaultTerminalThemes[value]);
}
ui.appearance.addEventListener("change", ({ target }) => {
  if (!themeLabels.has(target.value)) return;
  appearance = savedAppearance = target.value;
  syncThemePicker();
  updateAppearance();
  try { localStorage.setItem("con.remote.appearance", appearance); } catch { /* Optional. */ }
});
deviceScheme.addEventListener("change", () => {
  renderThemeSample(themeCards.get("system").sample, deviceTheme());
  updateAppearance();
});
syncThemePicker();
updateAppearance();
function loadDesktopThemes() {
  if (themeRequest) return themeRequest;
  const status = ui["appearance-status"];
  status.hidden = true;
  return themeRequest = fetch("/assets/terminal-themes.json", { credentials: "same-origin" })
    .then(response => {
      if (response.status === 404) {
        status.textContent = "Update the desktop to load more themes.";
        status.hidden = false;
        return [];
      }
      if (!response.ok) throw new Error("Theme catalog unavailable");
      return response.json();
    })
    .then(themes => {
      for (const theme of themes) {
        if (!theme.name || !Array.isArray(theme.ansi) || theme.ansi.length !== 16) continue;
        if (["paper-light", "flexoki-dark"].includes(theme.name)) continue;
        const value = `theme:${theme.name}`;
        if (desktopThemes.has(value)) continue;
        desktopThemes.set(value, theme);
        const label = theme.name === "tokyonight" ? "Tokyo Night"
          : theme.name.split("-").map(part => part[0].toUpperCase() + part.slice(1)).join(" ");
        themeLabels.set(value, label);
        addThemeCard(value, label, theme);
      }
      if (desktopThemes.has(savedAppearance)) appearance = savedAppearance;
      syncThemePicker();
      updateAppearance();
    })
    .catch(() => {
      status.textContent = "Themes unavailable. Reopen Settings to retry.";
      status.hidden = false;
      themeRequest = undefined;
    });
}

const settingsKey = "con.remote.terminal-keys";
const keyboardVisibility = ui["keyboard-visibility"];
try {
  if (localStorage.getItem(settingsKey) === "typing") keyboardVisibility.value = "typing";
} catch { /* The setting still applies for this visit. */ }
keyboardVisibility.addEventListener("change", () => {
  if (ui.composer.hasAttribute("data-input-open")) setTerminalKeys(keyboardVisibility.value === "always");
  try { localStorage.setItem(settingsKey, keyboardVisibility.value); } catch { /* Storage is optional. */ }
});
const keyboardInputMode = document.getElementById("keyboard-input-mode");
const keyboardInputKey = "con.remote.keyboard-input";
try {
  const saved = localStorage.getItem(keyboardInputKey);
  if (["auto", "live", "inline", "compose"].includes(saved)) keyboardInputMode.value = saved;
} catch { /* Storage is optional. */ }
keyboardInputMode.addEventListener("change", () => {
  try { localStorage.setItem(keyboardInputKey, keyboardInputMode.value); } catch { /* Storage is optional. */ }
});
const settingsSheet = ui["mobile-settings"];
function openSettings() {
  if (settingsSheet.open) return;
  renderThemeSample(themeCards.get("terminal").sample, session?.renderer?.hostTheme());
  void loadDesktopThemes();
  settingsSheet.showModal();
}
ui["open-settings"].addEventListener("click", openSettings);
// Require both ends of the gesture on the backdrop. Scrolling a sheet or
// dragging out of a preview must leave the dialog open.
for (const sheet of [settingsSheet, ui["saved-sheet"], ui["pane-switcher"], ui["create-sheet"]]) {
  let pressedOutside = false;
  const outside = event => {
    if (event.target !== sheet) return false;
    const bounds = sheet.getBoundingClientRect();
    return event.clientX < bounds.left || event.clientX >= bounds.right ||
      event.clientY < bounds.top || event.clientY >= bounds.bottom;
  };
  sheet.addEventListener("pointerdown", event => { pressedOutside = outside(event); });
  sheet.addEventListener("pointercancel", () => { pressedOutside = false; });
  sheet.addEventListener("click", event => {
    if (pressedOutside && outside(event) && !(sheet === ui["create-sheet"] && creating)) sheet.close();
    pressedOutside = false;
  });
}
settingsSheet.addEventListener("close", () => {
  const opener = ui["open-settings"];
  if (opener.getClientRects().length) opener.focus({ preventScroll: true });
});
const canvas = ui["terminal-canvas"];
const storeKey = "con.remote.surface";
const wideLayout = matchMedia("(min-width: 720px) and (min-height: 540px), (horizontal-viewport-segments: 2)");
const tabletopLayout = matchMedia("(vertical-viewport-segments: 2)");
const sideBySideFold = matchMedia("(horizontal-viewport-segments: 2)");
const tablet = /iPad/.test(navigator.userAgent) ||
  (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
const tabletTwoColumns = matchMedia("(orientation: landscape) and (min-width: 960px) and (min-height: 540px)");
const tabletFit = () => tablet && !sideBySideFold.matches && !tabletopLayout.matches;
const tabletFocus = () => tabletFit() && !tabletTwoColumns.matches;
const sidebarDocked = () => wideLayout.matches && !tabletFocus() && !tabletopLayout.matches;
let dockedSessionsVisible = true;
try {
  dockedSessionsVisible = localStorage.getItem("con.remote.docked-sessions") !== "hidden";
} catch { /* Keep the choice for this page. */ }
const fragment = new URLSearchParams(location.hash.slice(1));
if (navigator.userAgent.includes("conMobileEmbedded/1")) {
  document.getElementById("ios-desktops").hidden = false;
}
let returningFromEnrollment = fragment.get("ios") === "1" && fragment.has("ticket");
if (fragment.has("pair") || fragment.has("ticket") || fragment.has("challenge")) {
  const mode = fragment.get("ios") === "1" ? "#ios=1" : "";
  history.replaceState(null, "", location.pathname + location.search + mode);
}
const notifications = bindNotifications(ui.notifications, ui["notifications-toggle"], ui["notifications-detail"], fragment);
// Opening a second QR invitation in the same tab can be a fragment-only navigation.
window.addEventListener("hashchange", () => {
  if (new URLSearchParams(location.hash.slice(1)).has("pair")) location.reload();
});
const pairingCode = fragment.get("pair");
let selectedId = fragment.get("surface");
let showingInvitation = Boolean(pairingCode);
let pairRequest;
let browserClaim;
let invitation = /^[A-Za-z0-9_-]{43}$/.test(pairingCode ?? "") ? pairingCode : undefined;
ui["pair-host"].textContent = location.host;
try { selectedId ??= localStorage.getItem(storeKey); } catch { /* Storage can be disabled. */ }

// WebKit can pan the visual viewport as well as shrink it when showing
// the software keyboard. Keep the phone shell inside that visible rectangle.
const viewport = window.visualViewport;
if (viewport) {
  let layoutFrame = 0;
  const updateInputViewport = () => {
    if (layoutFrame) return;
    layoutFrame = requestAnimationFrame(() => {
      layoutFrame = 0;
      const body = document.body;
      const phone = body.hasAttribute("data-phone-terminal");
      const typing = phone ? ui.composer.hasAttribute("data-input-open") : ui.composer.contains(document.activeElement);
      if (typing && Math.abs(viewport.scale - 1) < 0.01 && viewport.height > 0) {
        body.style.setProperty("--visible-input-height", `${Math.floor(viewport.height)}px`);
        if (phone) body.style.setProperty("--visible-input-top", `${Math.max(0, viewport.offsetTop)}px`);
      } else {
        body.style.removeProperty("--visible-input-height");
        body.style.removeProperty("--visible-input-top");
      }
    });
  };
  viewport.addEventListener("resize", updateInputViewport);
  viewport.addEventListener("scroll", updateInputViewport);
  ui.composer.addEventListener("focusin", updateInputViewport);
  ui.composer.addEventListener("focusout", updateInputViewport);
  window.addEventListener("resize", updateInputViewport);
  ui["toggle-keyboard"].addEventListener("click", updateInputViewport);
}

let snapshot = { windows: [] };

let workspaceTask;
let wasm;
let selectedImage;
let previewRequest;
let previewOpener;
const retainedDrafts = new Map();

function connection(state, text) {
  ui.connection.dataset.state = state;
  if (ui.connection.textContent !== text) ui.connection.textContent = text;
}

function screenMessage(text, { connectionHint = false } = {}) {
  ui["screen-message"].toggleAttribute("data-connection-hint", connectionHint);
  if (ui["screen-message-text"].textContent !== text) ui["screen-message-text"].textContent = text;
  ui["screen-message"].hidden = !text;
}

function rememberSelection(id) {
  selectedId = id;
  try { localStorage.setItem(storeKey, id); } catch { /* Selection still applies. */ }
}

function layoutTerminalHeader() {
  const phone = !ui.workspace.hidden && (!wideLayout.matches || tabletFocus()) && !tabletopLayout.matches;
  if (phone !== document.body.hasAttribute("data-phone-terminal")) {
    document.body.style.removeProperty("--visible-input-top");
  }
  const docked = !ui.workspace.hidden && sidebarDocked();
  document.body.toggleAttribute("data-phone-terminal", phone);
  document.body.toggleAttribute("data-tablet-focus", !ui.workspace.hidden && tabletFocus());
  screen.toggleAttribute("data-fill-width", tabletFit());
  if (!screen.hasAttribute("data-fit-choice")) {
    screen.toggleAttribute("data-fit", tabletFit());
    ui.fit.setAttribute("aria-pressed", String(tabletFit()));
  }
  document.body.toggleAttribute("data-docked-terminal", docked);
  const sidebarHidden = docked && !dockedSessionsVisible;
  ui.workspace.toggleAttribute("data-sidebar-hidden", sidebarHidden);
  ui["session-list"].inert = sidebarHidden;
  const toggle = ui["sessions-toggle"];
  const expanded = docked ? dockedSessionsVisible : ui.workspace.hasAttribute("data-navigating");
  const toggleLabel = expanded ? "Hide sessions" : "Show sessions";
  toggle.setAttribute("aria-label", toggleLabel);
  toggle.setAttribute("aria-expanded", String(expanded));
  toggle.title = toggleLabel;
  const toggleParent = docked ? ui["terminal-header"] : ui.masthead;
  if (toggle.parentElement !== toggleParent) {
    const focused = document.activeElement === toggle;
    toggleParent.prepend(toggle);
    if (focused) toggle.focus({ preventScroll: true });
  }
  const options = ui["view-options"];
  const liveParent = phone ? ui["history-rail"] : options.parentElement;
  if (ui["live-output"].parentElement !== liveParent) liveParent.append(ui["live-output"]);
  options.hidden = false;
  if (ui.workspace.hasAttribute("data-navigating")) options.open = false;
  const listHeader = ui["list-header"];
  const browsing = phone && ui.workspace.hasAttribute("data-navigating");
  ui["return-terminal"].hidden = !browsing || !session;
  const statusParent = !phone && !docked ? ui.masthead : browsing ? listHeader.querySelector(".sessions-heading-group")
    : ui["terminal-location"].parentElement;
  if (ui.connection.parentElement !== statusParent) statusParent.append(ui.connection);
  const statusAnchor = statusParent === ui.masthead ? ui.connection : null;
  const listParent = browsing ? ui.masthead : ui["session-list"];
  if (listHeader.parentElement !== listParent) {
    if (browsing) listParent.insertBefore(listHeader, statusAnchor);
    else listParent.prepend(listHeader);
  }
  const parent = phone ? ui.masthead : ui["terminal-view"];
  const header = ui["terminal-header"];
  if (header.parentElement !== parent) {
    const focused = header.contains(document.activeElement) ? document.activeElement : null;
    if (phone) parent.insertBefore(header, statusAnchor);
    else parent.prepend(header);
    focused?.focus({ preventScroll: true });
  }
}

function navigate(open, restoreFocus = false) {
  const show = open && !sidebarDocked();
  const wasBrowsing = ui.workspace.hasAttribute("data-navigating");
  ui.workspace.toggleAttribute("data-navigating", show);
  ui.workspace.toggleAttribute("data-returning", wasBrowsing && !show && !reducedMotion.matches);
  if (show) closeTerminalInput();
  ui.terminal.inert = show;
  layoutTerminalHeader();
  if (show) (ui.tree.querySelector('[aria-current="true"]') ?? ui.refresh).focus();
  if (restoreFocus) ui["sessions-toggle"].focus();
}

ui["terminal-view"].addEventListener("animationend", event => {
  if (event.animationName === "terminal-return") ui.workspace.removeAttribute("data-returning");
});

async function paintPanePreview(surface, target, request) {
  const timeout = AbortSignal.timeout(4500);
  const signal = AbortSignal.any([request.signal, timeout]);
  const response = await fetch(`/api/surfaces/${surface.id}/output`, {
    method: "POST", credentials: "same-origin", redirect: "error", cache: "no-store",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ resume: null }), signal,
  });
  if (!response.ok || !response.body ||
      response.headers.get("content-type") !== "application/vnd.con.terminal-records.v1") {
    await response.body?.cancel();
    throw new Error("Preview unavailable");
  }
  let checkpoint;
  for await (const frame of readRecords(response.body)) {
    const { kind } = decodeRecord(frame);
    if (kind === CHECKPOINT || kind === VIEWPORT_CHECKPOINT) checkpoint = frame;
    break;
  }
  if (!checkpoint) throw new Error("Preview checkpoint unavailable");
  const [module, fontLoaded] = await Promise.all([wasmModule(), terminalFontLoad]);
  request.signal.throwIfAborted();
  const source = document.createElement("canvas");
  const mirror = await openCanvasTerminal(module, source, {
    cellWidth: 6, cellHeight: 12, baseline: 9, pixelRatio: 1,
    font: resolvedTerminalFont(fontLoaded, 10),
  });
  try {
    request.signal.throwIfAborted();
    mirror.accept(checkpoint);
    mirror.paint(terminalTheme());
    // A fixed number of cells stays recognizable even on a very wide host.
    target.width = Math.min(36 * 6, source.width);
    target.height = Math.min(12 * 12, source.height);
    const top = Math.max(0, Math.min(source.height - target.height, ((mirror.cursorRow ?? 0) - 8) * 12));
    target.getContext("2d").drawImage(source, 0, top, target.width, target.height,
      0, 0, target.width, target.height);
    target.parentElement.style.backgroundColor = mirror.background;
    target.hidden = false;
  } finally {
    mirror.dispose();
  }
}

function chooseSurface(id) {
  const surface = findSurface(snapshot, id);
  if (!surface) return;
  const reconnect = session?.id === id && !session.live;
  showSurface(surface);
  if (reconnect) window.dispatchEvent(new Event("con-terminal-resume"));
  drawTree();
  navigate(false, !sidebarDocked());
}

// Only desktop presentation metadata chooses an icon. A renamed terminal keeps its identity.
function surfaceGlyph(surface) {
  const glyph = document.createElement("span");
  glyph.className = "session-glyph";
  glyph.setAttribute("aria-hidden", "true");
  const symbol = document.createElement("span");
  const icon = surface?.icon;
  if (icon?.glyph && /^[\uE000-\uF8FF]$/u.test(icon.glyph)) {
    symbol.className = "program-glyph";
    symbol.textContent = icon.glyph;
    const placeholder = document.createElement("span");
    placeholder.className = "icon terminal-icon program-glyph-placeholder";
    glyph.append(placeholder);
  } else {
    symbol.className = "icon terminal-icon";
    if (/^[a-z][a-z0-9-]*\.svg$/.test(icon?.asset ?? "")) {
      symbol.style.setProperty("--symbol", localAssets
        ? `var(--con-asset-${icon.asset.slice(0, -4)})` : `url("/assets/${icon.asset}")`);
    }
  }
  glyph.append(symbol);
  return glyph;
}

function showPanePreviews(tab, opener) {
  const dialog = ui["pane-switcher"];
  previewRequest?.abort();
  const request = new AbortController();
  previewRequest = request;
  previewOpener = opener;
  dialog.toggleAttribute("data-from-terminal", opener === ui["current-panes"]);
  ui["pane-switcher-context"].textContent = sessionTitle(tab.title, "").name;
  const items = [];
  const cards = tab.panes.filter(pane => pane.surfaces.length).map(pane => {
    const surface = pane.surfaces.find(candidate => candidate.id === selectedId) ?? pane.surfaces[0];
    const card = document.createElement("section");
    card.className = "pane-preview";
    const button = document.createElement("button");
    button.type = "button";
    button.className = "pane-preview-open";
    if (surface.id === selectedId) button.setAttribute("aria-current", "true");
    const frame = document.createElement("div");
    frame.className = "pane-preview-frame";
    frame.setAttribute("aria-hidden", "true");
    const picture = document.createElement("canvas");
    picture.hidden = true;
    const status = document.createElement("span");
    status.textContent = "Loading preview";
    frame.append(picture, status);
    const title = document.createElement("span");
    title.className = "pane-caption";
    const label = document.createElement("span");
    label.className = "pane-caption-label";
    renderSessionTitle(label, surfaceCaption(surface));
    title.append(surfaceGlyph(surface), label);
    if (surface.id === selectedId) {
      const mark = document.createElement("span");
      mark.className = "pane-current-mark";
      mark.setAttribute("aria-hidden", "true");
      title.append(mark);
    }
    button.append(frame, title);
    button.addEventListener("click", () => {
      previewOpener = undefined;
      dialog.close();
      chooseSurface(surface.id);
    });
    card.append(button);
    for (const sibling of pane.surfaces) {
      if (sibling.id === surface.id) continue;
      const stackEntry = document.createElement("button");
      stackEntry.type = "button";
      stackEntry.className = "quiet-button pane-preview-sibling";
      const siblingLabel = document.createElement("span");
      siblingLabel.className = "session-copy";
      renderSessionTitle(siblingLabel, surfaceCaption(sibling));
      stackEntry.append(surfaceGlyph(sibling), siblingLabel);
      stackEntry.addEventListener("click", () => {
        previewOpener = undefined;
        dialog.close();
        chooseSurface(sibling.id);
      });
      card.append(stackEntry);
    }
    items.push({ surface, picture, status });
    return card;
  });
  ui["pane-previews"].replaceChildren(...cards);
  dialog.showModal();
  void (async () => {
    for (const { surface, picture, status } of items) {
      if (request.signal.aborted) break;
      try {
        await paintPanePreview(surface, picture, request);
        status.hidden = true;
      } catch {
        status.textContent = "Preview unavailable";
      }
    }
  })();
}

ui["pane-switcher"].addEventListener("close", () => {
  if (ui["pane-switcher"].open) return;
  previewRequest?.abort();
  previewRequest = undefined;
  // Retain the painted previews through the exit transition, including when
  // reduced motion makes that transition instantaneous.
  const sheet = ui["pane-switcher"];
  const previews = ui["pane-previews"];
  const first = previews.firstElementChild;
  Promise.allSettled(sheet.getAnimations().map(animation => animation.finished)).then(() => {
    if (!sheet.open && previews.firstElementChild === first) previews.replaceChildren();
  });
  let opener = previewOpener;
  if (opener && !opener.isConnected && opener.dataset.previewSurface) {
    opener = ui.tree.querySelector(`[data-preview-surface="${CSS.escape(opener.dataset.previewSurface)}"]`);
  }
  if (opener?.getClientRects().length) opener.focus({ preventScroll: true });
  previewOpener = undefined;
});

// Clip the beginning visually, preserving the original reading order for
// assistive technology, text selection and mixed-script paths.
function renderDirectory(element, location) {
  element.replaceChildren();
  if (!location) return;
  const path = document.createElement("bdi");
  path.dir = "ltr";
  path.textContent = location;
  element.append(path);
}

function renderSessionTitle(element, { name, location, path }) {
  const label = document.createElement("span");
  label.className = "session-name";
  label.textContent = name;
  element.append(label);
  if (!path) return;
  element.title = path;

  if (location) {
    const parent = document.createElement("small");
    parent.className = "session-path";
    renderDirectory(parent, location);
    element.append(parent);
  }
}

function drawTree() {
  const focused = ui.tree.contains(document.activeElement)
    ? document.activeElement.dataset.surface : undefined;
  const groups = snapshot.windows.map((window, index) => {
    const group = document.createElement("section");
    group.className = "workspace-window";
    if (snapshot.windows.length > 1) {
      const heading = document.createElement("h3");
      heading.className = "window-label";
      heading.textContent = window.title || `Window ${index + 1}`;
      group.append(heading);
    }
    for (const tab of window.tabs) {
      const tabGroup = document.createElement("div");
      tabGroup.className = "workspace-tab";
      const single = tab.panes.length === 1 && tab.panes[0].surfaces.length === 1
        ? tab.panes[0].surfaces[0] : null;
      if (single) tabGroup.classList.add("single-surface");
      const tabTitle = sessionTitle(tab.title);
      if (tab.title && (!single || tabTitle.name !== surfaceCaption(single).name)) {
        const heading = document.createElement("h4");
        heading.className = "tab-label";
        renderSessionTitle(heading, tabTitle);
        tabGroup.append(heading);
      }
      if (tab.panes.length > 1) {
        const preview = document.createElement("button");
        preview.type = "button";
        preview.dataset.previewSurface = tab.panes.find(pane => pane.surfaces.length)?.surfaces[0].id ?? "";
        preview.className = "quiet-button open-pane-previews";
        preview.textContent = tab.panes.length + " panes";
        preview.setAttribute("aria-label", `Preview ${preview.textContent} in ${tabTitle.name}`);
        preview.setAttribute("aria-haspopup", "dialog");
        preview.addEventListener("click", () => showPanePreviews(tab, preview));
        tabGroup.append(preview);
      }
      for (const [index, pane] of tab.panes.entries()) {
        const stack = document.createElement("div");
        stack.className = "workspace-pane";
        if (tab.panes.length > 1) {
          stack.setAttribute("role", "group");
          stack.setAttribute("aria-label", `Pane ${index + 1}`);
        }
        if (pane.surfaces.length > 1) stack.classList.add("surface-stack");
        for (const surface of pane.surfaces) {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "session";
          button.dataset.surface = surface.id;
          if (surface.id === selectedId) button.setAttribute("aria-current", "true");
          const title = document.createElement("span");
          title.className = "session-copy";
          renderSessionTitle(title, surfaceCaption(surface));
          button.append(surfaceGlyph(surface), title);
          stack.append(button);
        }
        tabGroup.append(stack);
      }
      group.append(tabGroup);
    }
    return group;
  });
  if (!groups.length) {
    const message = document.createElement("div");
    message.className = "empty-sessions";
    const title = document.createElement("strong");
    title.textContent = "No shared terminals";
    message.append(title, "Open a terminal on your desktop, then refresh Sessions.");
    groups.push(message);
  }
  ui.tree.replaceChildren(...groups);
  if (focused) {
    const row = [...ui.tree.querySelectorAll("[data-surface]")]
      .find(button => button.dataset.surface === focused);
    (row ?? ui.refresh).focus({ preventScroll: true });
  }
}

function setDrafts(id, pending) {
  const text = pending?.unsent.map(input => input.text).filter(Boolean).join("") ?? "";
  if (text) retainedDrafts.set(id, (retainedDrafts.get(id) ?? "") + text);
  if (session?.id === id) {
    ui["draft-text"].value = retainedDrafts.get(id) ?? "";
    ui.drafts.hidden = !ui["draft-text"].value;
    ui["view-options"].firstElementChild.setAttribute("aria-label",
      ui.drafts.hidden ? "Terminal options" : "Terminal options, saved input available");
    if (pending?.uncertain?.length) notice("Some input may have reached the terminal.");
    else if (pending?.ambiguous) notice("The last input may have reached the terminal.");
  }
}

let pasteHint;
function clearPasteHint() {
  if (pasteHint && ui["input-notice"].textContent === pasteHint) notice("");
}
function showPasteHint(message) {
  if (!ui["retry-input"].hidden) return;
  notice(message);
  pasteHint = message;
}
function notice(message) {
  pasteHint = undefined;
  ui["input-notice"].textContent = message;
  ui["input-feedback"].hidden = !message;
}

function updateKeyboardToggle(open) {
  const button = ui["toggle-keyboard"];
  const label = open ? "Hide keyboard" : "Open keyboard";
  button.setAttribute("aria-expanded", String(open));
  button.setAttribute("aria-label", label);
  button.title = label;
}

// A delayed permission prompt must never paste into a different edit.
let pasteRevision = 0;
ui.composer.addEventListener("input", clearPasteHint);
for (const event of ["input", "compositionstart", "keydown", "select"]) {
  ui.input.addEventListener(event, () => pasteRevision++);
}
function toggleDraft(open) {
  clearPasteHint();
  pasteRevision++;
  if (open && ui.input.value) {
    const previous = draftEditor.value;
    draftEditor.value = previous + (previous ? "\n" : "") + ui.input.value;
    terminalInput.reset();
    updateDraftComposer();
  }
  ui["editable-draft"].hidden = !open;
  syncTerminalKeys();
  ui["write-draft"].setAttribute("aria-expanded", String(open));
  updateDraftButton();
}
function updateDraftButton() {
  const open = !ui["editable-draft"].hidden;
  const saved = !open && Boolean(draftEditor.value);
  const label = open ? "Back to direct typing" : saved ? "Resume draft" : "Compose or dictate";
  ui["write-draft"].toggleAttribute("data-saved", saved);
  ui["write-draft"].title = label;
  ui["write-draft"].setAttribute("aria-label", label);
}
const draftEditor = ui["draft-editor"];
let draftComposing = false;
function updateDraftComposer() {
  updateDraftButton();
  const hasDraft = Boolean(draftEditor.value);
  const ready = session?.controlled && session.live && !draftComposing;
  ui["insert-draft"].hidden = !hasDraft;
  ui["insert-draft"].disabled = !ready;
  ui["draft-return"].disabled = !ready || hasDraft;
}
draftEditor.addEventListener("compositionstart", () => {
  draftComposing = true;
  updateDraftComposer();
});
draftEditor.addEventListener("compositionend", () => {
  draftComposing = false;
  updateDraftComposer();
});
draftEditor.addEventListener("blur", () => {
  draftComposing = false;
  updateDraftComposer();
});

ui["write-draft"].addEventListener("click", () => {
  const open = ui["editable-draft"].hidden;
  openTerminalInput({ compose: open });
});
ui.drafts.addEventListener("click", () => {
  viewOptions.open = false;
  closeTerminalInput();
  viewOptions.firstElementChild.focus({ preventScroll: true });
  ui["saved-sheet"].showModal();
});
document.getElementById("recover-draft").addEventListener("click", () => {
  if (!session?.controlled) return;
  const saved = retainedDrafts.get(session.id);
  if (!saved || !session.live || !session.canControl) return;
  ui["saved-sheet"].close();
  ui["draft-editor"].value += saved;
  updateDraftComposer();
  retainedDrafts.delete(session.id);
  setDrafts(session.id);
  openTerminalInput({ compose: true });
});
draftEditor.addEventListener("input", updateDraftComposer);
ui["insert-draft"].addEventListener("click", () => {
  const text = ui["draft-editor"].value;
  if (!text || ui["insert-draft"].disabled) return;
  if (new TextEncoder().encode(text).byteLength > 40 * 1024) {
    notice("Insert up to 40 KB at a time.");
    return;
  }
  enqueue({ kind: "paste", text });
  ui["draft-editor"].value = "";
  updateDraftComposer();
  ui["draft-editor"].focus({ preventScroll: true });
});
function closeTerminalInput() {
  if (!ui.composer.hasAttribute("data-input-open")) return;
  ui["draft-editor"].blur();
  toggleDraft(false);
  ui.input.blur();
  ui.composer.removeAttribute("data-input-open");
  setTerminalKeys(false);
  ui.composer.hidden = true;
  updateKeyboardToggle(false);
  ui["terminal-return"].hidden = true;
  document.body.style.removeProperty("--visible-input-height");
  document.body.style.removeProperty("--visible-input-top");
}

function setControl(allowed, active) {
  const opening = allowed && session?.takingControl && ui.composer.hasAttribute("data-input-open");
  if (!active && !opening) {
    closeTerminalInput();
    terminalInput.clearControl();
    toggleDraft(false);
  }
  ui["toggle-keyboard"].hidden = ui["compose-text"].hidden = ui["show-terminal-keys"].hidden = !allowed;
  ui["toggle-keyboard"].disabled = ui["compose-text"].disabled = ui["show-terminal-keys"].disabled =
    !active && !opening && !session?.live;
  ui["control-bar"].hidden = !allowed;
  document.getElementById("recover-draft").hidden = !active;
  ui.composer.hidden = !allowed || !ui.composer.hasAttribute("data-input-open") || (!active && !opening);
  ui.composer.setAttribute("aria-busy", String(Boolean(opening)));
  updateDraftComposer();
  ui["choose-image"].hidden = !allowed || !session?.canAttachImage;
  ui["choose-image"].disabled = !active;
  ui["terminal-paste"].disabled = !active || !session?.live;
}

function clearImage() {
  if (selectedImage) URL.revokeObjectURL(selectedImage.url);
  selectedImage = undefined;
  ui["image-thumb"].removeAttribute("src");
  ui["image-preview"].hidden = true;
  ui["image-file"].value = "";
}

function presentImage(file) {
  if (!session?.controlled || !session.canAttachImage) return;
  if (selectedImage?.busy || selectedImage?.queued) {
    notice("Finish the current image attachment first.");
    return;
  }
  if (!["image/png", "image/jpeg", "image/webp", "image/gif"].includes(file.type)) {
    notice("Choose a PNG, JPEG, WebP, or GIF image.");
    return;
  }
  if (file.size > 10_000_000) {
    notice("Choose an image smaller than 10 MB.");
    return;
  }
  clearImage();
  selectedImage = { file, url: URL.createObjectURL(file), busy: false, queued: false };
  ui["image-thumb"].src = selectedImage.url;
  ui["image-name"].textContent = file.name && file.name !== "image.png" ? file.name : "Image attachment";
  ui["image-size"].textContent = file.size < 1_000_000
    ? `${Math.max(1, Math.round(file.size / 1000))} KB`
    : `${(file.size / 1_000_000).toFixed(1)} MB`;
  ui["image-insert"].disabled = false;
  ui["image-remove"].disabled = false;
  ui["image-preview"].hidden = false;
  notice("");
}

function unlockImage() {
  if (!selectedImage) return;
  selectedImage.busy = false;
  selectedImage.queued = false;
  ui["image-insert"].disabled = false;
  ui["image-remove"].disabled = false;
}

function controlEnded(current, result, message) {
  current.controlled = false;
  setControl(current.canControl, false);
  unlockImage();
  notice(message);
  setDrafts(current.id, result.drafts);
}

async function send(current) {
  if (current !== session || !current.live || !current.controlled) return;
  ui["retry-input"].hidden = true;
  const control = current.control;
  const transport = current.transport;
  if (current.sending) {
    if (current.sending.control === control && current.sending.transport === transport) {
      // Add new packets to this transport's existing pipeline.
      void control.flush();
    }
    return;
  }
  current.sending = { control, transport };
  const result = await control.flush({ signal: transport, sendInput: current.sendInput })
    .finally(() => { current.sending = undefined; });
  if (current !== session) return;
  if (current.control !== control) {
    void send(current);
    return;
  }
  if (selectedImage?.ticket && result.uploads?.includes(selectedImage.ticket)) clearImage();
  if (result.state === "lease_lost" || result.state === "rejected" || result.state === "image_expired") {
    const messages = {
      lease_lost: "Remote control ended.",
      rejected: selectedImage?.queued
        ? "The terminal refused the image path."
        : "The desktop blocked this paste. The text is kept below.",
      image_expired: "The image expired. Open the keyboard and insert it again.",
    };
    controlEnded(current, result, messages[result.state]);
  } else if (result.state === "unconfirmed") {
    notice(current.live ? "Input could not be confirmed." : "Input pending confirmation.");
    ui["retry-input"].hidden = !current.live;
    if (current.transport !== transport && current.live) void send(current);
  } else {
    notice("");
    if (current.transport !== transport && current.live) void send(current);
  }
}

function enqueue(input) {
  const current = session;
  if (!current) return false;
  if (current.live && current.takingControl && current.beforeLease.length < 32) {
    current.beforeLease.push(input);
    return true;
  }
  if (!current.live || !current.controlled || !current.control.enqueue(input)) {
    if (input.text) {
      setDrafts(current.id, { unsent: [input] });
      notice("Input saved for recovery.");
    } else if (input.kind !== "scroll") {
      notice(current.live ? "Input is on hold." : "Key ignored while reconnecting.");
    }
    return false;
  }
  if (input.kind !== "tap" && input.kind !== "scroll" && !current.followTail) jumpToLive(current);
  void send(current);
  return true;
}

let selectionRevision = 0;
function closeSelection(restoreFocus = false) {
  if (ui["text-selection"].hidden) return;
  selectionRevision++;
  ui["text-selection"].hidden = true;
  ui["selection-text"].value = "";
  ui["selection-status"].textContent = "";
  ui["select-text"].setAttribute("aria-expanded", "false");
  if (restoreFocus) (ui["view-options"].hidden ? ui["select-text"] : ui["view-options"].firstElementChild).focus();
}

const scrollThumb = ui["scrollback-thumb"];
const scrollTrack = scrollThumb.parentElement;
let scrollThumbTimer;
let scrollThumbDrag;

const historyPreview = ui["scrollback-preview"];
const previewCanvas = historyPreview.querySelector("canvas");
const previewCaption = historyPreview.querySelector("figcaption");

function updateHistoryPreview(current) {
  const drag = scrollThumbDrag;
  if (!drag || drag.session !== current || canvas.hidden) return;
  const { width } = canvas.getBoundingClientRect();
  const ratio = canvas.width / width;
  if (!Number.isFinite(ratio) || !ratio) return;
  const context = previewCanvas.getContext("2d");
  if (!context) return;
  const x = Math.min(canvas.width - 1, Math.max(0, screen.scrollLeft * ratio));
  const sampleWidth = Math.min(canvas.width - x, screen.clientWidth * ratio);
  const sampleHeight = Math.min(canvas.height, sampleWidth * previewCanvas.height / previewCanvas.width);
  if (sampleWidth <= 0 || sampleHeight <= 0) return;

  context.clearRect(0, 0, previewCanvas.width, previewCanvas.height);
  context.drawImage(canvas, x, 0, sampleWidth, sampleHeight, 0, 0, previewCanvas.width, previewCanvas.height);
  const trackBounds = scrollTrack.getBoundingClientRect();
  const y = scrollThumb.offsetTop + scrollThumb.offsetHeight / 2;
  historyPreview.style.setProperty("--preview-center", `${trackBounds.top - screen.getBoundingClientRect().top + y}px`);
  const range = current.renderer?.viewport();
  if (range) {
    const position = scrollThumb.getAttribute("aria-valuenow");
    previewCaption.textContent = position === "100" ? "Live" : `Line ${(range.offset + 1).toLocaleString()}`;
  }
  historyPreview.hidden = false;
}

function scrollbackEnd(current) {
  return Math.max(0, Math.min(Math.ceil(current.historyHeight ?? 0), screen.scrollHeight - screen.clientHeight));
}

function updateScrollThumb(current) {
  const end = current ? scrollbackEnd(current) : 0;
  scrollThumb.hidden = !end;
  if (!end) {
    clearTimeout(scrollThumbTimer);
    scrollThumb.removeAttribute("data-visible");
    scrollThumbDrag = undefined;
    scrollThumb.removeAttribute("data-dragging");
    historyPreview.hidden = true;
    return;
  }
  const track = scrollTrack.clientHeight;
  if (!track) return;
  const height = Math.min(track, 44);
  const position = Math.min(1, screen.scrollTop / end);
  scrollThumb.style.setProperty("--scroll-thumb-height", `${height}px`);
  scrollThumb.style.setProperty("--scroll-thumb-y", `${(track - height) * position}px`);
  scrollThumb.setAttribute("aria-valuemax", "100");
  scrollThumb.setAttribute("aria-valuenow", String(Math.round(position * 100)));
}

function revealScrollThumb(current) {
  updateScrollThumb(current);
  if (scrollThumb.hidden || !scrollTrack.clientHeight) return;
  scrollThumb.setAttribute("data-visible", "");
  clearTimeout(scrollThumbTimer);
  if (!scrollThumbDrag) {
    scrollThumbTimer = setTimeout(() => scrollThumb.removeAttribute("data-visible"), 1000);
  }
}

scrollThumb.addEventListener("pointerdown", event => {
  if (!event.isPrimary || event.button !== 0 || !session) return;
  const travel = scrollTrack.clientHeight - scrollThumb.offsetHeight;
  if (travel <= 0) return;
  event.preventDefault();
  scrollThumb.setPointerCapture(event.pointerId);
  scrollThumbDrag = {
    pointer: event.pointerId, session, y: event.clientY, top: screen.scrollTop,
    scale: scrollbackEnd(session) / travel,
  };
  scrollThumb.setAttribute("data-dragging", "");
  revealScrollThumb(session);
  updateHistoryPreview(session);
});
scrollThumb.addEventListener("pointermove", event => {
  const drag = scrollThumbDrag;
  if (!drag || drag.session !== session || drag.pointer !== event.pointerId) return;
  screen.scrollTop = Math.max(0, Math.min(scrollbackEnd(session), drag.top + (event.clientY - drag.y) * drag.scale));
});
scrollThumb.addEventListener("lostpointercapture", () => {
  scrollThumbDrag = undefined;
  scrollThumb.removeAttribute("data-dragging");
  historyPreview.hidden = true;
  if (session) revealScrollThumb(session);
});
scrollThumb.addEventListener("keydown", event => {
  if (!session) return;
  const end = scrollbackEnd(session);
  const increments = {
    ArrowUp: -session.rowHeight, ArrowDown: session.rowHeight,
    PageUp: -screen.clientHeight, PageDown: screen.clientHeight,
    Home: -end, End: end,
  };
  const increment = increments[event.key];
  if (!Number.isFinite(increment)) return;
  event.preventDefault();
  screen.scrollTop = Math.max(0, Math.min(end, screen.scrollTop + increment));
});

function positionViewport(current, y) {
  const end = screen.scrollHeight - screen.clientHeight;
  screen.scrollTop = Math.max(0, Math.min(y, end));
  current.programmaticScroll = screen.scrollTop;
  ui["live-output"].hidden = current.followTail;
  updateScrollThumb(current);
}

function synchronizeViewport(current, resized = false) {
  const range = current.renderer?.viewport();
  if (resized || !current.canvasHeight) current.canvasHeight = canvas.getBoundingClientRect().height;
  const height = current.canvasHeight;
  if (!range?.rows || !height || canvas.hidden) return;
  const rowHeight = height / range.rows;
  const maxRow = Math.max(0, range.total - range.rows);
  const history = maxRow * rowHeight;
  const geometryChanged = current.rowHeight !== rowHeight || current.viewportRows !== range.rows ||
    current.historyHeight !== history;
  if (geometryChanged) {
    buffer.style.setProperty("--canvas-height", `${height}px`);
    buffer.style.setProperty("--history-height", `${history}px`);
    current.historyHeight = history;
    current.rowHeight = rowHeight;
    current.viewportRows = range.rows;
  }
  if (geometryChanged || resized) {
    screen.toggleAttribute("data-history-scroll", screen.scrollHeight > screen.clientHeight);
  }
  const cursor = current.renderer.cursorRow;
  if (current.followTail) {
    if (resized || geometryChanged || current.scrollRow !== range.offset || current.cursorRow !== cursor) {
      // The live grid can be taller than the phone after the keyboard opens.
      // Follow the cursor within that grid instead of scrolling to its last row.
      const padding = getComputedStyle(screen);
      const visibleHeight = screen.clientHeight - parseFloat(padding.paddingTop) - parseFloat(padding.paddingBottom);
      const start = Math.min(Math.ceil(history), screen.scrollHeight - screen.clientHeight);
      let offset = Math.max(0, screen.scrollTop - start);
      if (cursor !== null) {
        const cursorTop = cursor * rowHeight;
        offset = Math.max(0, Math.min(cursorTop, Math.max(offset, cursorTop + rowHeight - visibleHeight)));
      }
      positionViewport(current, start + offset);
    }
  } else if (current.scrollRow !== range.offset || (resized && geometryChanged)) {
    positionViewport(current, range.offset * rowHeight);
  }
  current.cursorRow = cursor;
  current.scrollRow = range.offset;
  if (geometryChanged) updateScrollThumb(current);
}

function jumpToLive(current) {
  stopScrollGlide();
  if (!current?.renderer || canvas.hidden) return;
  current.followTail = true;
  current.renderer.scrollToRow();
  positionViewport(current, Math.ceil(current.historyHeight ?? 0));
  current.scrollRow = undefined;
  current.repaint?.();
}

let suppressTapUntil = 0;
// WebKit can deliver a synthesized MouseEvent without pointerType.
let touchPointer = false;
screen.addEventListener("pointerdown", event => { touchPointer = event.pointerType === "touch"; });
screen.addEventListener("click", event => {
  const current = session;
  if (!current?.live || event.button !== 0 || !event.detail ||
      (performance.now() < suppressTapUntil && event.sourceCapabilities?.firesTouchEvents !== false)) return;
  if (current.canControl && current.followTail &&
      current.renderer?.isInputPoint(event.clientX, event.clientY, touchPointer)) {
    openTerminalInput();
    return;
  }
  const position = current.renderer?.hitTest(event.clientX, event.clientY);
  if (current.controlled && position) enqueue({ kind: "tap", ...position });
});
function terminalScrollTarget(x, y, touch = false) {
  const current = session;
  if (!current?.live || !current.canControl || !current.followTail || canvas.hidden ||
      !current.renderer?.mouseTracking) return;
  if (touch) {
    // Fingers can straddle a fitted grid or begin on the viewport padding.
    // Clamp the wheel origin to a visible cell. A tap still needs an exact hit.
    const bounds = canvas.getBoundingClientRect();
    const viewport = screen.getBoundingClientRect();
    const left = Math.max(bounds.left, viewport.left);
    const right = Math.min(bounds.right, viewport.right);
    const top = Math.max(bounds.top, viewport.top);
    const bottom = Math.min(bounds.bottom, viewport.bottom);
    if (right - left <= 1 || bottom - top <= 1) return;
    x = Math.max(left, Math.min(x, right - 1));
    y = Math.max(top, Math.min(y, bottom - 1));
  }
  const position = current.renderer.hitTest(x, y);
  if (position) return { current, position, remainder: 0 };
}

function sendTerminalScroll(target, pixels) {
  const { current, position } = target;
  if (session !== current || !current.live || !current.followTail ||
      !current.renderer?.mouseTracking) return;
  target.remainder += pixels / (current.rowHeight || 17);
  const lines = Math.max(-8, Math.min(8, Math.trunc(target.remainder)));
  if (!lines) return;
  target.remainder %= 1;
  if (!current.controlled && !current.takingControl) {
    current.takingControl = true;
    void claimControl(current, { forScroll: true });
  }
  enqueue({ kind: "scroll", ...position, lines });
}

let wheelTarget;
screen.addEventListener("wheel", event => {
  if (!event.cancelable || event.ctrlKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY)) return;
  const target = terminalScrollTarget(event.clientX, event.clientY);
  if (!target) { wheelTarget = undefined; return; }
  event.preventDefault();
  const { row, column } = target.position;
  if (wheelTarget?.current === target.current &&
      wheelTarget.position.row === row && wheelTarget.position.column === column) {
    target.remainder = wheelTarget.remainder;
  }
  wheelTarget = target;
  const scale = event.deltaMode === 1 ? (target.current.rowHeight || 17)
    : event.deltaMode === 2 ? screen.clientHeight : 1;
  sendTerminalScroll(target, event.deltaY * scale);
}, { passive: false });

let swipe;
let holdTimer;
function cancelHold() {
  clearTimeout(holdTimer);
  holdTimer = undefined;
}
screen.addEventListener("contextmenu", event => {
  if (touchPointer && !canvas.hidden) event.preventDefault();
});
document.addEventListener("visibilitychange", cancelHold);
window.addEventListener("blur", cancelHold);
let scrollGlide = 0;
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

function stopScrollGlide() {
  cancelAnimationFrame(scrollGlide);
  scrollGlide = 0;
}

function glideHistory(pan) {
  if (pan.target || reducedMotion.matches || performance.now() - pan.lastTime > 85 ||
      Math.abs(pan.velocity) < .35) return;
  let speed = Math.max(-2.5, Math.min(2.5, pan.velocity));
  let last = performance.now();
  let offset = screen.scrollTop;
  const advance = time => {
    scrollGlide = 0;
    if (session !== pan.session || canvas.hidden) return;
    const elapsed = Math.min(32, Math.max(0, time - last));
    last = time;
    offset += speed * elapsed;
    screen.scrollTop = offset;
    speed *= Math.exp(-elapsed / 140);
    if (Math.abs(speed) >= .06 && offset > 0 && offset < screen.scrollHeight - screen.clientHeight) {
      scrollGlide = requestAnimationFrame(advance);
    }
  };
  scrollGlide = requestAnimationFrame(advance);
}
screen.addEventListener("wheel", stopScrollGlide, { passive: true });
scrollThumb.addEventListener("pointerdown", stopScrollGlide);

function touchGeometry(touches) {
  const first = touches[0];
  const second = touches[1] ?? first;
  return {
    x: (first.clientX + second.clientX) / 2,
    y: (first.clientY + second.clientY) / 2,
    spread: Math.hypot(first.clientX - second.clientX, first.clientY - second.clientY),
  };
}

function suppressTouchTap() {
  suppressTapUntil = performance.now() + 700;
}

screen.addEventListener("touchstart", event => {
  cancelHold();
  stopScrollGlide();
  swipe = undefined;
  const count = event.touches.length;
  if (count === 1) suppressTapUntil = 0;
  else suppressTouchTap();
  if (count < 1 || count > 2 || !session?.renderer || canvas.hidden) return;
  const origin = touchGeometry(event.touches);
  swipe = {
    ...origin, count, lastY: origin.y, session, claimed: false,
    target: terminalScrollTarget(origin.x, origin.y, true),
    scrollTop: screen.scrollTop, velocity: 0, lastTime: performance.now(),
  };
  if (count === 1) {
    const pan = swipe;
    holdTimer = setTimeout(() => {
      if (pan !== swipe || pan.session !== session || canvas.hidden || document.hidden) return;
      const snapshot = session.renderer?.selectionAt(pan.x, pan.y);
      if (!snapshot?.text) return;
      pan.selecting = true;
      suppressTouchTap();
      openSelection(snapshot);
    }, 480);
  }
}, { passive: true });
screen.addEventListener("touchmove", event => {
  const pan = swipe;
  if (!pan || pan.session !== session || event.touches.length !== pan.count) return;
  const point = touchGeometry(event.touches);
  const dx = point.x - pan.x;
  const dy = point.y - pan.y;
  if (pan.selecting) return;
  if (Math.hypot(dx, dy) >= 6) {
    cancelHold();
    suppressTouchTap();
  }
  if (!event.cancelable || (!pan.target && screen.scrollHeight <= screen.clientHeight)) return;
  if (!pan.claimed) {
    if (Math.abs(point.spread - pan.spread) > 14 + Math.abs(dy) * .65) {
      swipe = undefined;
      return;
    }
    if (Math.abs(dy) < 6 || Math.abs(dy) < Math.abs(dx)) return;
    pan.claimed = true;
  }
  event.preventDefault();
  const time = performance.now();
  const delta = pan.lastY - point.y;
  const speed = delta / Math.max(8, time - pan.lastTime);
  if (pan.target) {
    // A quick thumb flick covers more rows without accumulating a remote scroll tail.
    sendTerminalScroll(pan.target, delta * (1 + Math.min(1.2, Math.abs(speed) * .6)));
  } else {
    screen.scrollTop = pan.scrollTop - dy;
  }
  pan.velocity = .35 * pan.velocity + .65 * speed;
  pan.lastY = point.y;
  pan.lastTime = time;
}, { passive: false });
screen.addEventListener("touchend", event => {
  cancelHold();
  if (swipe?.selecting) suppressTouchTap();
  if (swipe?.claimed && !event.touches?.length) glideHistory(swipe);
  if (swipe?.claimed || swipe?.count === 2 || suppressTapUntil > performance.now()) suppressTouchTap();
  swipe = undefined;
}, { passive: true });
screen.addEventListener("touchcancel", () => {
  cancelHold();
  suppressTouchTap();
  swipe = undefined;
}, { passive: true });
screen.addEventListener("scroll", () => {
  const current = session;
  const range = current?.renderer?.viewport();
  if (!range?.rows || !current.rowHeight || canvas.hidden ||
      screen.scrollTop === current.programmaticScroll) return;
  current.programmaticScroll = undefined;
  revealScrollThumb(current);
  const liveStart = scrollbackEnd(current);
  current.followTail = screen.scrollTop >= liveStart - 1;
  ui["live-output"].hidden = current.followTail;
  const maxRow = Math.max(0, range.total - range.rows);
  const row = current.followTail ? maxRow : Math.max(0, Math.floor(screen.scrollTop / current.rowHeight));
  if (row === range.offset) return;
  current.renderer.scrollToRow(row === maxRow ? undefined : row);
  current.scrollRow = row;
  current.repaint?.();
}, { passive: true });
let screenContentWidth, screenContentHeight;
const viewSize = new ResizeObserver(entries => {
  const { width, height } = entries.find(entry => entry.target === screen)?.contentRect ?? {};
  if (height !== undefined && height !== screenContentHeight) {
    screenContentHeight = height;
    if (!screen.hasAttribute("data-fit")) session?.repaint?.();
  }
  if (width !== undefined && width !== screenContentWidth) {
    screenContentWidth = width;
    if (tabletFit() && screen.hasAttribute("data-fit")) session?.repaint?.();
  }
  if (session?.renderer) {
    synchronizeViewport(session, true);
    if (ui.input.hasAttribute("data-composing")) positionInput(session);
  }
});
viewSize.observe(screen);
viewSize.observe(canvas);

function clearSession() {
  if (session) finishFirstTerminalCover();
  stopScrollGlide();
  wheelTarget = undefined;
  swipe = undefined;
  suppressTapUntil = 0;
  closeSelection();
  ui["select-text"].hidden = true;
  clearImage();
  if (session) {
    setDrafts(session.id, { unsent: session.beforeLease });
    const draft = [draftEditor.value, ui.input.value].filter(Boolean).join("\n");
    if (draft) setDrafts(session.id, { unsent: [{ text: draft }] });
    setDrafts(session.id, session.control.retire());
    session.abort.abort();
    session.renderer?.dispose();
    cancelAnimationFrame(session.paint);
  }
  toggleDraft(false);
  ui["draft-editor"].value = "";
  updateDraftComposer();
  session = undefined;
  canvas.hidden = true;
  screen.removeAttribute("data-tui-scroll");
  screen.removeAttribute("data-history-scroll");
  updateScrollThumb();
  canvas.width = canvas.height = 0;
  buffer.style.removeProperty("--canvas-height");
  buffer.style.removeProperty("--history-height");
  ui["live-output"].hidden = true;
  screen.style.removeProperty("background-color");
  ui.terminal.style.removeProperty("--live-terminal-background");
  terminalBackground = undefined;
  updateAppearance();
  terminalInput.reset();
  ui.fit.hidden = true;
  ui["saved-sheet"].close();
  ui["draft-text"].value = "";
  ui.drafts.hidden = true;
  ui["view-options"].firstElementChild.setAttribute("aria-label", "Terminal options");
  ui["retry-input"].hidden = true;
  notice("");
  setControl(false, false);
}

function wasmModule() {
  wasm ??= fetch("/assets/ghostty-vt.wasm", { signal: AbortSignal.timeout(30_000) }).then(response => {
    if (!response.ok) throw new Error("Could not load the terminal engine");
    return WebAssembly.compileStreaming(response);
  }).catch(error => {
    wasm = undefined;
    throw error;
  });
  return wasm;
}

const terminalFallback = '"Menlo", "Consolas", "PingFang SC", ui-monospace, monospace';
// OpenMono's 600/1000 advance occupies exactly one eight-pixel cell.
const terminalFont = `13.333333px "OpenMono Nerd", ${terminalFallback}`;
let terminalFontLoaded;
const terminalFontLoad = (localAssets
  ? (globalThis.conLocalTerminalFont ?? Promise.resolve(false))
  : document.fonts.load(terminalFont).then(faces => faces.length > 0))
  .catch(() => false)
  .then(loaded => {
    terminalFontLoaded = loaded;
    document.documentElement.toggleAttribute("data-terminal-font-ready", loaded);
    session?.repaint?.();
    return loaded;
  });
const resolvedTerminalFont = (loaded, size) =>
  `${size}px ${loaded ? '"OpenMono Nerd", ' : ""}${terminalFallback}`;

async function follow(current) {
  const { signal } = current.abort;
  function schedulePaint(mirror) {
    // Decode the checkpoint and replay independently of the font. Only the
    // first visible frame waits for the final typeface.
    if (current.paint || !mirror || !current.caughtUp || terminalFontLoaded === undefined) return;
    current.paint = requestAnimationFrame(() => {
      current.paint = 0;
      if (signal.aborted || current.renderer !== mirror) return;
      mirror.paint(terminalTheme());
      screen.toggleAttribute("data-tui-scroll", current.canControl && current.followTail && mirror.mouseTracking);
      if (terminalBackground !== mirror.background) {
        screen.style.backgroundColor = terminalBackground = mirror.background;
        ui.terminal.style.setProperty("--live-terminal-background", terminalBackground);
        if (appearance === "terminal") updateAppearance();
      }
      if (canvas.hidden) {
        canvas.hidden = false;
        finishFirstTerminalCover();
        ui.fit.hidden = false;
        ui["select-text"].hidden = false;
        screenMessage("");
      }
      synchronizeViewport(current);
      if (scrollThumbDrag) updateHistoryPreview(current);
      if (ui.input.hasAttribute("data-composing")) positionInput(current);
      if (current.caughtUp && !current.live) {
        current.live = true;
        setControl(current.canControl, current.controlled);
        connection("live", "Connected");
        if (current.controlled) void send(current);
      }
    });
  }
  const output = new TerminalOutput(current.id, async () => {
    const module = await wasmModule();
    if (signal.aborted) throw new Error("Terminal closed");
    const mirror = await openCanvasTerminal(module, canvas, {
      cellWidth: 8, cellHeight: 17, baseline: 13, pixelRatio: devicePixelRatio,
      displayHeight: () => document.body.hasAttribute("data-phone-terminal") &&
        !tabletFit() && !screen.hasAttribute("data-fit") ? screenContentHeight : undefined,
      displayWidth: () => tabletFit() && screen.hasAttribute("data-fit") ? screenContentWidth : undefined,
      font: terminalFont,
    });
    if (signal.aborted) {
      mirror.dispose();
      throw new Error("Terminal closed");
    }
    current.renderer = mirror;
    current.repaint = () => schedulePaint(mirror);
    return {
      get sequence() { return mirror.sequence; },
      accept(frame) {
        const result = mirror.accept(frame);
        if (result === "applied" && current.caughtUp) schedulePaint(mirror);
        return result;
      },
      dispose() {
        cancelAnimationFrame(current.paint);
        current.paint = 0;
        mirror.dispose();
        if (current === session && current.renderer === mirror) {
          closeSelection();
          current.followTail = true;
          current.canvasHeight = undefined;
          ui["live-output"].hidden = true;
          canvas.hidden = true;
          updateScrollThumb();
          ui.fit.hidden = true;
          ui["select-text"].hidden = true;
        }
      },
    };
  }, epoch => {
    if (current !== session) return;
    const replaced = Boolean(current.epoch);
    if (replaced) {
      closeSelection();
      current.followTail = true;
      ui["live-output"].hidden = true;
      canvas.hidden = true;
      ui.fit.hidden = true;
      ui["select-text"].hidden = true;
      screenMessage("Connecting to terminal", { connectionHint: true });
    }
    const wasControlling = current.controlled || current.takingControl;
    if (replaced) {
      if (ui.input.value) setDrafts(current.id, { unsent: [{ text: ui.input.value }] });
      terminalInput.reset();
    }
    const drafts = current.control.retire();
    current.epoch = epoch;
    setDrafts(current.id, { unsent: current.beforeLease.splice(0) });
    current.controlled = current.takingControl = false;
    current.control = new TerminalControl(current.id, fetch, { epoch });
    ui["retry-input"].hidden = true;
    if (replaced && wasControlling) {
      controlEnded(current, { drafts }, "The terminal restarted. Open the keyboard to type again.");
    } else {
      setControl(current.canControl, false);
    }
  });
  await followVisibleOutput({
    async connect(options) {
      current.transport = options.signal;
      try {
        await output.connectSocket({
          ...options,
          onCaughtUp(sendInput) {
            current.sendInput = sendInput;
            current.caughtUp = true;
            schedulePaint(current.renderer);
          },
        });
      } finally {
        if (current === session && !signal.aborted) {
          current.sendInput = undefined;
          ui["retry-input"].hidden = true;
          current.caughtUp = current.live = false;
          cancelAnimationFrame(current.paint);
          current.paint = 0;
          setControl(current.canControl, current.controlled);
          connection("retry", "Reconnecting");
        }
      }
    },
    signal,
    onRetry(firstFailure) {
      if (firstFailure) void refreshWorkspace();
      connection("retry", "Reconnecting");
      if (canvas.hidden) screenMessage("Waiting for the terminal", { connectionHint: true });
    },
  });
}

ui["current-panes"].addEventListener("click", () => {
  const entry = findSurface(snapshot, selectedId);
  if (entry) showPanePreviews(entry.tab, ui["current-panes"]);
});

let firstTerminalCover;
function finishFirstTerminalCover() {
  clearTimeout(firstTerminalCover);
  document.body.removeAttribute("data-first-terminal");
}

function showSurface(entry) {
  ui["new-terminal"].hidden = !snapshot.can_create || !entry;
  const identity = document.getElementById("terminal-identity");
  const iconKey = entry?.surface.icon?.asset || entry?.surface.icon?.glyph || (entry ? "terminal" : "");
  if (identity.dataset.key !== iconKey) {
    identity.dataset.key = iconKey;
    identity.replaceChildren(...(entry ? [surfaceGlyph(entry.surface)] : []));
  }
  ui["current-panes"].hidden = !(entry?.tab.panes.length > 1);
  if (!entry) {
    clearSession();
    ui["terminal-title"].textContent = "Sessions";
    ui["terminal-title"].removeAttribute("title");
    ui["terminal-location"].textContent = "";
    screenMessage(selectedId ? "This session is unavailable." : "No shared terminals");
    return;
  }
  const { surface } = entry;
  const title = surfaceCaption(surface);
  ui["terminal-title"].textContent = title.name;
  ui["terminal-title"].title = title.path ?? "";
  renderDirectory(ui["terminal-location"], title.location);
  if (session?.id === surface.id) {
    session.canControl = surface.can_control;
    session.canAttachImage = surface.can_attach_image;
    if (!session.canAttachImage) clearImage();
    setControl(session.canControl, session.controlled && session.canControl);
    return;
  }
  clearSession();
  const current = {
    id: surface.id, canControl: surface.can_control, canAttachImage: surface.can_attach_image, controlled: false,
    abort: new AbortController(), control: new TerminalControl(surface.id), beforeLease: [], paint: 0, followTail: true,
  };
  session = current;
  connection("connecting", "Connecting");
  rememberSelection(current.id);
  setDrafts(current.id);
  screen.scrollTop = screen.scrollLeft = 0;
  screenMessage("Connecting to terminal", { connectionHint: true });
  setControl(current.canControl, false);
  // The checkpoint stream and engine download can advance together.
  void wasmModule().catch(() => {});
  void follow(current);
}

function showAccessGate() {
  ui["create-sheet"].close();
  ui["mobile-settings"].close();
  ui["pane-switcher"].close();
  const id = session?.id ?? selectedId;
  clearSession();
  notifications.reset();
  ui.setup.hidden = false;
  ui.workspace.hidden = true;
  navigate(false);
  ui["sessions-toggle"].hidden = true;
  ui["pair-panel"].hidden = true;
  ui["access-gate"].hidden = false;
  const draft = retainedDrafts.get(id) ?? "";
  ui["access-draft-text"].value = draft;
  ui["access-draft"].hidden = !draft;
  connection("pair", "Sign-in required");
}

function startupState(state) {
  const failed = state === "unavailable";
  ui["startup-title"].textContent = failed ? "Desktop unavailable"
    : state === "retry" ? "Waiting for desktop" : "Connecting to desktop";
  ui["startup-detail"].hidden = !failed;
  ui["startup-progress"].hidden = failed;
  ui["retry-connection"].hidden = !failed;
}

async function refreshWorkspace({ retry = true } = {}) {
  if (showingInvitation) return;
  if (workspaceTask) return workspaceTask;
  startupState(retry ? "connecting" : "retry");
  workspaceTask = (async () => {
    try {
      const result = await readWorkspace({ signal: AbortSignal.timeout(12_000) });
      if (showingInvitation) return;
      if (result.signInRequired) {
        showAccessGate();
        return;
      }
      ui["access-gate"].hidden = true;
      ui["pair-panel"].hidden = false;
      // Only a response from the desktop authorization layer can require pairing.
      if (result.pairingRequired) {
        ui["mobile-settings"].close();
        ui["pane-switcher"].close();
        clearSession();
        ui["create-sheet"].close();
        notifications.reset();
        ui.setup.hidden = false;
        ui.workspace.hidden = true;
        navigate(false);
        ui["sessions-toggle"].hidden = true;
        connection("pair", "Pairing required");
        if (result.pairingRequired === "grant_not_valid") {
          setPairError("This device’s approval is no longer valid. Pair again from your desktop.");
        }
        return;
      }
      if (!result.workspace) throw new Error("Workspace unavailable");
      const changed = JSON.stringify(snapshot) !== JSON.stringify(result.workspace);
      const wasClosed = ui.workspace.hidden;
      snapshot = result.workspace;
      if (changed || wasClosed) {
        ui.setup.hidden = true;
        const entry = findSurface(snapshot, selectedId);
        if (wasClosed && entry && !returningFromEnrollment) {
          document.body.setAttribute("data-first-terminal", "");
          firstTerminalCover = setTimeout(finishFirstTerminalCover, 3000);
        }
        ui.workspace.hidden = false;
        layoutTerminalHeader();
        ui["sessions-toggle"].hidden = false;
        showSurface(entry);
        ui["pane-switcher"].close();
        drawTree();
      }
      if (wasClosed) {
        void notifications.prepare();
        void loadDesktopThemes();
      }
      if (returningFromEnrollment) {
        returningFromEnrollment = false;
        openSettings();
      }
      if (!session) connection("ready", "Connected");
      else if (session.live) connection("live", "Connected");
    } catch {
      if (!session?.live) connection("retry", "Reconnecting");
      if (retry) {
        startupState("retry");
        setTimeout(() => void refreshWorkspace({ retry: false }), 1500);
      } else if (ui.workspace.hidden && ui.setup.hidden) {
        startupState("unavailable");
        connection("retry", "Desktop unavailable");
      }
    }
  })().finally(() => { workspaceTask = undefined; });
  return workspaceTask;
}

ui["retry-connection"].addEventListener("click", () => {
  connection("connecting", "Connecting");
  void refreshWorkspace();
});
ui["sessions-toggle"].addEventListener("click", () => {
  if (!sidebarDocked()) {
    navigate(!ui.workspace.hasAttribute("data-navigating"));
    return;
  }
  dockedSessionsVisible = !dockedSessionsVisible;
  try {
    localStorage.setItem("con.remote.docked-sessions", dockedSessionsVisible ? "visible" : "hidden");
  } catch { /* Keep the choice for this page. */ }
  layoutTerminalHeader();
});
for (const query of [wideLayout, tabletTwoColumns, tabletopLayout, sideBySideFold]) {
  query.addEventListener("change", () => navigate(false));
}
ui["return-terminal"].addEventListener("click", () => navigate(false, true));
let createAnchor;
let creating = false;
ui["new-terminal"].addEventListener("click", () => {
  const entry = findSurface(snapshot, selectedId);
  if (!entry || !snapshot.can_create || creating) return;
  createAnchor = entry.surface.id;
  const { name, location } = surfaceCaption(entry.surface);
  ui["create-context"].textContent = [name, location].filter(Boolean).join(" — ");
  ui["create-status"].textContent = "";
  ui["create-sheet"].showModal();
});

ui["create-sheet"].addEventListener("click", async event => {
  const kind = event.target.closest("[data-create]")?.dataset.create;
  if (!kind || creating || !createAnchor) return;
  creating = true;
  const sheet = ui["create-sheet"];
  const buttons = sheet.querySelectorAll("[data-create]");
  for (const button of buttons) button.disabled = true;
  ui["create-status"].textContent = "Opening terminal…";
  try {
    const response = await fetch("/api/surfaces/" + encodeURIComponent(createAnchor) + "/create", {
      method: "POST", credentials: "same-origin", redirect: "error",
      headers: { "Content-Type": "application/json" }, body: JSON.stringify(kind),
    });
    if (!response.ok) throw new Error(response.status === 409
      ? "Check the selected terminal and any open dialog on the desktop."
      : response.status === 403 ? "This device needs host control access." : "Check the desktop connection.");
    const {surface_id: id} = await response.json();
    // The PTY and its output endpoint appear after desktop layout creation.
    for (let attempt = 0; attempt < 20; attempt++) {
      await refreshWorkspace({ retry: false });
      if (findSurface(snapshot, id)) {
        if (sheet.open) { sheet.close(); chooseSurface(id); }
        return;
      }
      await new Promise(resolve => setTimeout(resolve, 250));
    }
    ui["create-status"].textContent = "Created on the desktop. Refresh Sessions to open it.";
  } catch (error) {
    ui["create-status"].textContent = error instanceof TypeError
      ? "Connection interrupted. Check Sessions before trying again." : error.message;
  } finally {
    creating = false;
    for (const button of buttons) button.disabled = false;
  }
});

ui.refresh.addEventListener("click", async () => {
  ui.refresh.setAttribute("aria-busy", "true");
  try {
    await refreshWorkspace();
  } finally {
    ui.refresh.removeAttribute("aria-busy");
  }
});
ui.tree.addEventListener("click", event => {
  const id = event.target.closest("[data-surface]")?.dataset.surface;
  if (!id) return;
  chooseSurface(id);
});
document.addEventListener("keydown", event => {
  if (event.key !== "Escape" || ui["saved-sheet"].open || ui["create-sheet"].open || ui["mobile-settings"].open || ui["pane-switcher"].open) return;
  if (ui.workspace.hasAttribute("data-navigating")) navigate(false, true);
  else closeSelection(true);
});
window.addEventListener("con-terminal-resume", () => void refreshWorkspace());
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    terminalInput.clearControl();
    closeSelection();
  } else void refreshWorkspace();
});
window.addEventListener("pageshow", event => {
  if (event.persisted) void refreshWorkspace();
});
navigator.serviceWorker?.addEventListener("message", event => {
  const worker = new URL("/mobile-worker.mjs", location.origin).href;
  if (event.source?.scriptURL !== worker || event.data?.type !== "open-surface") return;
  const { surface } = event.data;
  if (typeof surface !== "string" || !/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(surface)) return;
  navigate(false);
  selectedId = surface;
  showSurface(findSurface(snapshot, surface));
  drawTree();
  void refreshWorkspace();
});
window.addEventListener("online", () => void refreshWorkspace());
setInterval(() => {
  if (!document.hidden && !ui.workspace.hidden) void refreshWorkspace();
}, 5000);
const viewOptions = ui["view-options"];
document.addEventListener("pointerdown", event => {
  if (viewOptions.open && !viewOptions.contains(event.target)) viewOptions.open = false;
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && viewOptions.open) {
    viewOptions.open = false;
    viewOptions.firstElementChild.focus();
    event.preventDefault();
  }
});
ui["select-text"].addEventListener("click", () => openSelection());
function openSelection(snapshot) {
  if (!ui["text-selection"].hidden || !session?.renderer || canvas.hidden) return;
  viewOptions.open = false;
  const text = snapshot?.text ?? session.renderer.visibleText();
  const field = ui["selection-text"];
  field.value = text;
  field.setSelectionRange(0, 0);
  ui["selection-copy"].disabled = !text;
  ui["selection-copy"].textContent = "Copy all";
  ui["selection-status"].textContent = text ? "Hold to select text" : "No visible text.";
  ui["text-selection"].hidden = false;
  ui["select-text"].setAttribute("aria-expanded", "true");
  field.scrollTop = 0;
  if (snapshot?.hit) {
    // Mobile engines do not consistently reveal a programmatic selection.
    // Measure with the actual wrapping, font and insets before the first paint.
    let top = 0;
    if (field.scrollHeight > field.clientHeight) {
      const height = field.clientHeight;
      field.value = text.slice(0, snapshot.hit.end);
      field.style.flex = "0 0 1px";
      const prefixHeight = field.scrollHeight;
      field.style.removeProperty("flex");
      field.value = text;
      top = prefixHeight - height / 2 - parseFloat(getComputedStyle(field).lineHeight);
    }
    field.focus({ preventScroll: true });
    field.setSelectionRange(snapshot.hit.start, snapshot.hit.end);
    field.scrollTop = top;
    showSelectionAction();
  } else {
    ui["selection-done"].focus({ preventScroll: true });
  }
}
ui["selection-done"].addEventListener("click", () => closeSelection(true));
function showSelectionAction() {
  if (ui["text-selection"].hidden) return;
  const field = ui["selection-text"];
  const selected = field.selectionEnd > field.selectionStart;
  ui["selection-copy"].textContent = selected ? "Copy selection" : "Copy all";
  ui["selection-status"].textContent = selected ? "Text selected" : field.value ? "Hold to select text" : "No visible text.";
}
ui["selection-text"].addEventListener("select", showSelectionAction);
ui["selection-text"].addEventListener("selectionchange", showSelectionAction);
ui["selection-copy"].addEventListener("click", async () => {
  const text = ui["selection-text"];
  const { selectionStart, selectionEnd, value } = text;
  const revision = selectionRevision;
  const hasSelection = selectionStart !== selectionEnd;
  try {
    await navigator.clipboard.writeText(hasSelection ? value.slice(selectionStart, selectionEnd) : value);
    if (revision === selectionRevision) ui["selection-status"].textContent = "Copied.";
  } catch {
    if (revision !== selectionRevision) return;
    text.focus();
    text.setSelectionRange(hasSelection ? selectionStart : 0, hasSelection ? selectionEnd : value.length);
    ui["selection-status"].textContent = "Use your device’s Copy command.";
  }
});
ui["live-output"].addEventListener("click", () => {
  jumpToLive(session);
  screen.focus({ preventScroll: true });
});
ui.fit.addEventListener("click", () => {
  if (viewOptions.open) {
    viewOptions.open = false;
    viewOptions.firstElementChild.focus();
  }
  screen.setAttribute("data-fit-choice", "");
  const fitted = screen.toggleAttribute("data-fit");
  ui.fit.setAttribute("aria-pressed", String(fitted));
  if (session) {
    synchronizeViewport(session, true);
    session.repaint?.();
  }
});
ui["retry-input"].addEventListener("click", () => { if (session) void send(session); });
async function claimControl(current, { forScroll = false } = {}) {
  const control = current.control;
  const result = await control.takeControl({ signal: current.abort.signal });
  if (current !== session || current.control !== control) return;
  current.takingControl = false;
  current.controlled = result.state === "controlled";
  const pending = current.beforeLease.splice(0);
  const scrollOnly = forScroll && !ui.composer.hasAttribute("data-input-open");
  if (current.controlled) {
    notice("");
    for (const input of pending) enqueue(input);
  } else if (scrollOnly) {
    notice("Could not scroll the terminal. Try again.");
  } else {
    setDrafts(current.id, { unsent: pending });
    const draft = draftEditor.value;
    if (draft) {
      setDrafts(current.id, { unsent: [{ text: draft }] });
      draftEditor.value = "";
      updateDraftComposer();
    }
    notice("Could not start typing. Try again.");
  }
  setControl(current.canControl, current.controlled);
  setDrafts(current.id, result.drafts);
  if (!current.controlled && !scrollOnly) {
    ui["toggle-keyboard"].focus({ preventScroll: true });
  }
}

function positionInput(current) {
  const point = current.renderer?.inputAnchor();
  const bounds = screen.getBoundingClientRect();
  // Cover the block cursor with an opaque, square-edged preedit run.
  // Keep the native textarea and selection intact, including on WebKit.
  const height = Math.max(22, Math.ceil(point?.rowHeight ?? 0) + 1);
  // Only measure the short marked run. A long composition scrolls inside
  // the native field rather than wrapping onto the next terminal line.
  const width = Math.min(Math.max(28, ui.input.value.slice(0, 32)
    .replace(/[^\x00-\x7f]/g, "xx").length * 10 + 8), 280, Math.max(1, bounds.width));
  const x = Math.max(bounds.left, Math.min(point?.x ?? bounds.left + 8, bounds.right - width));
  const y = Math.max(bounds.top, Math.min(point ? point.y + (point.rowHeight - height) / 2 : bounds.bottom - height - 8, bounds.bottom - height));
  const style = ui.input.style;
  style.setProperty("--terminal-input-x", `${Math.floor(x)}px`);
  style.setProperty("--terminal-input-y", `${Math.floor(y)}px`);
  style.setProperty("--preedit-width", `${width}px`);
  style.setProperty("--preedit-height", `${height}px`);
  style.setProperty("--preedit-ink", point?.ink ?? "var(--ink)");
}

function openTerminalInput({ compose, keys } = {}) {
  const current = session;
  if (!current?.live || !current.canControl) return;
  if (!current.controlled && !current.takingControl) {
    current.takingControl = true;
    void claimControl(current);
  }
  const alreadyOpen = ui.composer.hasAttribute("data-input-open");
  compose ??= alreadyOpen ? !ui["editable-draft"].hidden : keyboardInputMode.value === "compose";
  if (keys !== undefined || !alreadyOpen) {
    setTerminalKeys(keys ?? keyboardVisibility.value === "always");
  }
  ui.composer.setAttribute("data-input-open", "");
  updateKeyboardToggle(true);
  setControl(current.canControl, current.controlled);
  // Focus in the tap handler so iOS can open its keyboard before the network reply.
  toggleDraft(compose);
  if (!compose) {
    const icon = findSurface(snapshot, current.id)?.surface.icon;
    terminalInput.setInline(inlineEditing(keyboardInputMode.value,
      tablet || /iPhone|iPod/.test(navigator.userAgent), icon));
    positionInput(current);
  }
  (compose ? draftEditor : ui.input).focus({ preventScroll: true });
}
function setTerminalKeys(visible) {
  ui.composer.toggleAttribute("data-show-terminal-keys", visible);
  syncTerminalKeys();
}
function syncTerminalKeys() {
  const direct = ui.composer.hasAttribute("data-input-open") && ui["editable-draft"].hidden;
  const visible = direct && ui.composer.hasAttribute("data-show-terminal-keys");
  if (!visible) terminalInput.clearControl();
  ui["terminal-return"].hidden = !direct || visible;
  ui["show-terminal-keys"].setAttribute("aria-pressed", String(visible));
}

ui["compose-text"].addEventListener("click", () => {
  viewOptions.open = false;
  openTerminalInput({ compose: true });
});
ui["show-terminal-keys"].addEventListener("click", () => {
  const show = ui["show-terminal-keys"].getAttribute("aria-pressed") !== "true";
  viewOptions.open = false;
  openTerminalInput({ compose: false, keys: show });
});
ui["toggle-keyboard"].addEventListener("click", () => {
  if (ui.composer.hasAttribute("data-input-open")) {
    closeTerminalInput();
    ui["toggle-keyboard"].focus({ preventScroll: true });
    return;
  }
  openTerminalInput();
});
ui["terminal-return"].addEventListener("mousedown", event => event.preventDefault());
ui["terminal-return"].addEventListener("click", () => {
  ui.input.focus({ preventScroll: true });
  terminalInput.sendKey("Enter");
});
// Keep textarea focus without suppressing WebKit’s synthesized touch clicks.
ui.composer.addEventListener("mousedown", event => {
  if (event.target.closest("[data-key], [data-modifier], #terminal-paste, #write-draft, #choose-image, #insert-draft")) event.preventDefault();
});
ui.composer.addEventListener("click", event => {
  const key = event.target.closest("[data-key]:not(:disabled)")?.dataset.key;
  if (key || event.target.closest("[data-modifier]")) pasteRevision++;
  if (key) terminalInput.sendKey(key);
});
ui["keyboard-control"].addEventListener("click", () => {
  terminalInput.toggleControl();
  ui.input.focus({ preventScroll: true });
});
const terminalInput = bindTerminalInput(ui.input, {
  onInput: enqueue,
  onPreedit: visible => {
    ui.input.toggleAttribute("data-composing", visible);
    if (visible && session) positionInput(session);
  },
  onControlChanged: active => ui["keyboard-control"].setAttribute("aria-pressed", String(active)),
  onRejected: text => {
    if (session) setDrafts(session.id, { unsent: [{ text }] });
    notice("This input was kept as a draft.");
  },
  onImage: presentImage,
});

const pasteButton = ui["terminal-paste"];
pasteButton.addEventListener("click", async () => {
  clearPasteHint();
  const current = session;
  if (!current?.live || !current.controlled || pasteButton.hasAttribute("aria-busy")) return;
  if (terminalInput.isComposing()) return showPasteHint("Finish composing before pasting.");
  const control = current.control;
  const transport = current.transport;
  const revision = pasteRevision;
  const valid = () => session === current && current.live && current.controlled &&
    current.control === control && current.transport === transport && revision === pasteRevision && !ui.composer.hidden &&
    ui["editable-draft"].hidden && ui.composer.hasAttribute("data-show-terminal-keys");
  pasteButton.setAttribute("aria-busy", "true");
  try {
    let content;
    try {
      content = await readPaste(navigator.clipboard);
    } catch {
      if (!valid()) return;
      if (ui.input.value && draftEditor.value) return showPasteHint("Finish typing before opening your draft.");
      openTerminalInput({ compose: true });
      showPasteHint("Touch and hold in Compose, then choose Paste.");
      return;
    }
    if (!valid()) return;
    const { text, image } = content;
    if (image) {
      if (selectedImage) return showPasteHint("Finish the current attachment first.");
      if (!current.canAttachImage) return showPasteHint("This session cannot receive images.");
      return presentImage(new File([image], "Clipboard." + image.type.split("/")[1], { type: image.type }));
    }
    switch (pasteRoute(text)) {
      case "empty": return showPasteHint("No text or image to paste.");
      case "large": return showPasteHint("Paste up to 40 KB at a time.");
      case "unsafe": return showPasteHint("Clipboard contains unsupported control characters.");
      case "review":
        if (draftEditor.value || ui.input.value) {
          showPasteHint("Finish your current text before pasting multiple lines.");
          return;
        }
        draftEditor.value = text;
        updateDraftComposer();
        openTerminalInput({ compose: true });
        return;
      default:
        if (terminalInput.paste(text)) ui.input.focus({ preventScroll: true });
    }
  } finally {
    pasteButton.removeAttribute("aria-busy");
  }
});

ui["choose-image"].addEventListener("click", () => ui["image-file"].click());
ui["image-file"].addEventListener("change", () => {
  const [file] = ui["image-file"].files;
  if (file) presentImage(file);
});
ui["image-remove"].addEventListener("click", clearImage);
ui["image-insert"].addEventListener("click", async () => {
  const current = session;
  const image = selectedImage;
  if (!current?.live || !current.controlled || !image || image.busy || image.queued) return;
  image.busy = true;
  ui["image-insert"].disabled = true;
  ui["image-remove"].disabled = true;
  notice("Uploading image");
  const control = current.control;
  const result = await control.queueImage(image.file, { signal: current.abort.signal });
  if (current !== session || current.control !== control || image !== selectedImage) return;
  if (result.state === "queued") {
    image.queued = true;
    image.ticket = result.uploadId;
    await send(current);
    return;
  }
  if (result.state === "lease_lost") {
    controlEnded(current, result, "Remote control ended. The image is still here.");
    return;
  }
  unlockImage();
  notice(result.status === 415
    ? "The desktop could not read this image."
    : "The image could not be queued. Try again.");
});

function setPairError(message = "") {
  const error = ui["pair-error"];
  error.hidden = !message;
  if (error.textContent !== message) error.textContent = message;
}

function invitationEnded() {
  resetPairing();
  showingInvitation = true;
  ui["pair-title"].textContent = "Invitation ended";
  ui["pair-intro"].textContent = "Choose New invitation on your computer, then scan the new code or paste its link here.";
  ui["pair-form"].hidden = true;
  ui["pair-another"].hidden = false;
  ui["pair-sessions"].hidden = false;
  ui["pair-title"].focus({ preventScroll: true });
  connection("pair", "Invitation ended");
}

function pairEntry() {
  ui["pair-title"].textContent = "Pair with your desktop";
  ui["pair-intro"].textContent = invitation
    ? "Request access, then approve this phone or tablet in con."
    : "Paste the invitation from the phone button in con.";
  ui["pair-form"].hidden = false;
  ui["pair-entry"].hidden = Boolean(invitation);
  ui.code.disabled = Boolean(invitation);
  ui["pair-button"].disabled = false;
  ui["pair-button"].textContent = "Pair this device";
  ui["pair-confirmation"].hidden = true;
  ui["pair-cancel"].hidden = !invitation;
}

function showPairConfirmation(number) {
  if (!ui["pair-confirmation"].hidden && ui["pair-number"].dataset.number === number) return;
  ui["pair-title"].textContent = "Check your desktop";
  ui["pair-intro"].textContent = "If these digits match the ones in con, approve the request there.";
  ui["pair-form"].hidden = true;
  ui["pair-confirmation"].hidden = false;
  ui["pair-number"].dataset.number = number;
  ui["pair-number"].textContent = number.slice(0, 3) + " " + number.slice(3);
  ui["pair-spoken"].textContent = "Confirmation code: " + [...number].join(", ");
  ui["pair-confirmation"].focus({ preventScroll: true });
}

function resetPairing() {
  showingInvitation = false;
  invitation = browserClaim = undefined;
  ui.code.value = "";
  ui.code.removeAttribute("aria-invalid");
  ui["pair-sessions"].hidden = ui["pair-another"].hidden = true;
  ui["pair-number"].textContent = ui["pair-spoken"].textContent = "";
  delete ui["pair-number"].dataset.number;
  pairEntry();
  setPairError();
}

async function openExistingSession() {
  resetPairing();
  await workspaceTask;
  await refreshWorkspace();
  if (!ui.workspace.hidden) ui["terminal-title"].focus({ preventScroll: true });
  else if (!ui["pair-panel"].hidden) ui["pair-title"].focus({ preventScroll: true });
}

ui["pair-another"].addEventListener("click", () => {
  resetPairing();
  showingInvitation = true;
  connection("pair", "Pairing required");
  ui.code.focus();
});
ui["pair-sessions"].addEventListener("click", openExistingSession);
ui["pair-cancel"].addEventListener("click", () => {
  const claim = browserClaim;
  pairRequest?.abort();
  pairRequest = undefined;
  // Cancel only this browser's claim. A dropped cancellation still expires on the desktop.
  if (claim) void fetch("/api/pair", {
    method: "DELETE", credentials: "same-origin", redirect: "error", keepalive: true,
    headers: { "Content-Type": "application/json" }, body: JSON.stringify(claim),
  }).catch(() => {});
  resetPairing();
  ui["pair-title"].focus({ preventScroll: true });
  connection("pair", "Pairing cancelled");
  void refreshWorkspace();
});

function invitationCode(value) {
  const text = value.trim();
  if (/^[A-Za-z0-9_-]{43}$/.test(text)) return text;
  try {
    const url = new URL(text);
    if (url.origin !== location.origin || url.username || url.password || url.pathname !== "/") return;
    const code = new URLSearchParams(url.hash.slice(1)).get("pair");
    if (/^[A-Za-z0-9_-]{43}$/.test(code ?? "")) return code;
  } catch { /* Incomplete link or code. */ }
}

ui.code.addEventListener("input", () => {
  ui.code.removeAttribute("aria-invalid");
  setPairError();
});

ui["pair-form"].addEventListener("submit", async event => {
  event.preventDefault();
  if (pairRequest) return;
  const code = invitation ?? invitationCode(ui.code.value);
  if (!code) {
    ui.code.setAttribute("aria-invalid", "true");
    setPairError("Paste the full pairing link or invitation code for this desktop.");
    ui.code.focus();
    return;
  }
  if (browserClaim?.code !== code) {
    const entropy = crypto.getRandomValues(new Uint8Array(32));
    const proof = btoa(String.fromCharCode(...entropy)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    browserClaim = { code, proof };
  }
  // Keep the secret out of the rendered UI after accepting a pasted invitation.
  invitation = code;
  ui.code.value = "";
  pairEntry();
  const request = new AbortController();
  pairRequest = request;
  showingInvitation = true;
  ui["pair-sessions"].hidden = true;
  ui["pair-button"].disabled = true;
  ui["pair-button"].textContent = "Requesting access…";
  setPairError();
  const body = JSON.stringify(browserClaim);
  const deadline = setTimeout(() => request.abort(), 605_000);
  const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
  let backoff = 1000;
  try {
    while (!request.signal.aborted) {
      let response;
      try {
        response = await fetch("/api/pair", {
          method: "POST", credentials: "same-origin", redirect: "manual", cache: "no-store",
          headers: { "Content-Type": "application/json" }, body, signal: request.signal,
        });
      } catch {
        request.signal.throwIfAborted();
      }
      request.signal.throwIfAborted();
      if (!response || response.status >= 500 || response.status === 429) {
        connection("retry", "Reconnecting");
        const delay = Number(response?.headers.get("Retry-After")) * 1000;
        await wait(Math.max(backoff, Math.min(15000, delay || 0)));
        backoff = Math.min(6000, backoff * 2);
        continue;
      }
      if (response.type === "opaqueredirect" || response.status === 401) {
        resetPairing();
        showAccessGate();
        return;
      }
      if (response.status === 202) {
        const { confirmation } = await response.json();
        request.signal.throwIfAborted();
        if (typeof confirmation !== "string" || !/^\d{6}$/.test(confirmation)) throw new Error("Invalid pairing response");
        backoff = 1000;
        showPairConfirmation(confirmation);
        connection("pair", "Waiting for approval");
        await wait(1200);
        continue;
      }
      if (response.status === 403) break;
      if (!response.ok) throw new Error("Unexpected pairing response");
      if (response.status !== 204) {
        const { device_id } = await response.json();
        request.signal.throwIfAborted();
        if (typeof device_id !== "string" || !device_id) throw new Error("Invalid desktop response");
      }
      resetPairing();
      selectedId = fragment.get("surface");
      try { localStorage.removeItem(storeKey); } catch { /* Selection was reset. */ }
      await workspaceTask;
      await refreshWorkspace();
      if (pairRequest === request && !ui.workspace.hidden) ui["terminal-title"].focus({ preventScroll: true });
      return;
    }
    if (pairRequest === request) invitationEnded();
  } catch {
    if (pairRequest !== request) return;
    if (request.signal.aborted) invitationEnded();
    else {
      pairEntry();
      setPairError("Unable to read the desktop’s response. Try pairing again.");
      ui["pair-button"].focus({ preventScroll: true });
      connection("pair", "Pairing interrupted");
      return;
    }
  } finally {
    clearTimeout(deadline);
    if (pairRequest === request) pairRequest = undefined;
  }
});
pairEntry();
if (showingInvitation) {
  ui.setup.hidden = false;
  connection("pair", "Pairing required");
  if (!invitation) setPairError("This link is incomplete. Open a fresh invitation from con.");
} else {
  // Begin the workspace request and engine compilation without waiting on either.
  void refreshWorkspace();
  void wasmModule().catch(() => {});
}
