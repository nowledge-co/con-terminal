const namedKeys = new Set([
  "Enter", "Escape", "Tab", "Backspace", "Delete", "ArrowUp", "ArrowDown",
  "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown", "Insert",
]);
const virtualKeys = new Map([
  ["insertLineBreak", "Enter"],
  ["insertParagraph", "Enter"],
  ["deleteContentBackward", "Backspace"],
  ["deleteContentForward", "Delete"],
]);
const encoder = new TextEncoder();
const printable = value => !/[\p{Cc}\p{Cs}]/u.test(value);

// Dictation can arrive as ordinary insertText, with no recording boundary.
// Decide before the first character and keep that choice for the edit.
export function inlineEditing(mode, appleTouch, icon) {
  return mode === "inline" || (mode === "auto" && appleTouch &&
    /^(amp|antigravity|claude|cline|codex|cursor|dim|droid|gemini|goose|grok|herdr|hermes|kilo|kimi|kiro|mimo|opencode|pi|qoder|qwen)\.svg$/.test(icon?.asset));
}

// Read only in a trusted tap. Prefer the text representation of rich content.
export async function readPaste(clipboard) {
  if (!clipboard?.read) return { text: await clipboard.readText() };
  const items = await clipboard.read();
  const plain = items.find(item => item.types.includes("text/plain"));
  if (plain) return { text: await (await plain.getType("text/plain")).text() };
  for (const item of items) {
    const type = item.types.find(t => ["image/png", "image/jpeg", "image/webp", "image/gif"].includes(t));
    if (type) return { image: await item.getType(type) };
  }
  return {};
}

export function pasteRoute(text) {
  if (!text) return "empty";
  if (encoder.encode(text).byteLength > 40 * 1024) return "large";
  if (!printable(text.replace(/[\t\r\n]/g, ""))) return "unsafe";
  return /[\t\r\n]/.test(text) ? "review" : "direct";
}

export function terminalKey(event) {
  const { key, ctrlKey: ctrl, altKey: alt, shiftKey: shift, metaKey: meta } = event;
  if (!key || event.isComposing || event.keyCode === 229 || meta) return null;
  if (ctrl && !alt && (key.toLowerCase() === "v" || (shift && key.toLowerCase() === "c"))) {
    return null; // Allow the browser to deliver its clipboard operation.
  }
  const named = namedKeys.has(key) || /^F(?:[1-9]|1\d|2[0-4])$/.test(key);
  const modifiedCharacter = (ctrl || alt) && !event.getModifierState?.("AltGraph")
    && Array.from(key).length === 1 && printable(key);
  if (!named && !modifiedCharacter) return null;
  return { kind: "key", key, modifiers: { ctrl: !!ctrl, alt: !!alt, shift: !!shift, meta: false } };
}

/**
 * Binds a terminal's input textarea. onInput receives intentions, not VT bytes.
 * The surrounding client must bind them to an active input lease and handle
 * acknowledgment and reconnect. onImage receives a file for the separate
 * staged-upload workflow. It never inserts a path or submits a key.
 */
export function bindTerminalInput(textarea, {
  onInput, onImage, onRejected, onControlChanged, onPreedit,
  schedule = callback => requestAnimationFrame(callback),
  cancel = handle => cancelAnimationFrame(handle),
}) {
  let composing = false;
  let inline = false;
  let editing = false;
  let control = false;
  let pending = null;
  let pendingKind = "text";
  const bindings = [];
  function listen(type, callback) {
    textarea.addEventListener(type, callback);
    bindings.push([type, callback]);
  }
  function setControl(active) {
    if (control === active) return;
    control = active;
    onControlChanged?.(active);
  }
  function emitKey(operation) {
    if (control) {
      setControl(false);
      operation = { ...operation, modifiers: { ...operation.modifiers, ctrl: true } };
    }
    onInput(operation);
  }
  function emitText(kind, text) {
    if (!text) return;
    const valid = kind === "paste" ? printable(text.replace(/[\t\r\n]/g, "")) : printable(text);
    if (!valid || encoder.encode(text).byteLength > 40 * 1024) {
      onRejected?.(text);
      return false;
    }
    return onInput({ kind, text }) !== false;
  }
  function flush() {
    pending = null;
    if (composing) return false;
    const text = textarea.value;
    editing = false;
    onPreedit?.(false);
    textarea.value = "";
    const kind = pendingKind;
    pendingKind = "text";
    if (control && kind === "text" && /^[a-z]$/i.test(text)) {
      emitKey({ kind: "key", key: text.toLowerCase() });
    } else if (text) {
      setControl(false);
      return emitText(kind, text);
    }
  }
  function queue(kind = "text") {
    if (kind === "paste") pendingKind = kind;
    if (pending === null) pending = schedule(flush);
  }
  function flushBeforeOperation() {
    if (pending !== null) cancel(pending);
    return flush();
  }
  function dispatchKey(operation) {
    if (flushBeforeOperation() !== false) emitKey(operation);
  }

  listen("compositionstart", () => {
    setControl(false);
    composing = true;
    onPreedit?.(true);
  });
  listen("compositionend", () => {
    composing = false;
    // Safari and Chromium place the final committed input on different sides
    // of compositionend. Read the textarea once after the event batch.
    onPreedit?.(inline && Boolean(textarea.value));
    if (inline) editing = true;
    else queue();
  });
  listen("input", event => {
    if (event.isComposing || composing) return onPreedit?.(true);
    // Some software keyboards apply Return before delivering a usable event.
    if (virtualKeys.get(event.inputType) === "Enter") {
      const offset = (textarea.selectionStart ?? textarea.value.length) - 1;
      if (textarea.value[offset] === "\n") {
        textarea.value = textarea.value.slice(0, offset) + textarea.value.slice(offset + 1);
      }
      dispatchKey({ kind: "key", key: "Enter" });
      return;
    }
    if (inline && !control) {
      if (["insertFromDrop", "insertFromPaste"].includes(event.inputType)) pendingKind = "paste";
      // Let the keyboard own selection, deletions and replacement ranges.
      // Even an empty intermediate result can be part of a rewrite.
      editing = true;
      onPreedit?.(Boolean(textarea.value));
      return;
    }
    if (event.inputType !== "insertText") setControl(false);
    if (event.inputType === "insertText" && pending === null) {
      flush();
      return;
    }
    queue(["insertFromPaste", "insertFromDrop"].includes(event.inputType) ? "paste" : "text");
  });
  listen("keydown", event => {
    if (composing || event.defaultPrevented) return;
    const operation = terminalKey(event);
    if (!operation) return;
    if (inline && editing && ["Backspace", "Delete", "ArrowLeft", "ArrowRight", "Home", "End"]
      .includes(operation.key)) return;
    event.preventDefault();
    dispatchKey(operation);
  });
  listen("beforeinput", event => {
    if (composing || event.isComposing || event.defaultPrevented || !event.cancelable) return;
    const key = virtualKeys.get(event.inputType);
    if (!key || (inline && editing && key !== "Enter")) return;
    event.preventDefault();
    dispatchKey({ kind: "key", key });
  });
  listen("paste", event => {
    if (composing || event.defaultPrevented || !event.clipboardData) return;
    const file = Array.from(event.clipboardData.files ?? []).find(item => item.type.startsWith("image/"));
    const text = event.clipboardData.getData("text/plain");
    if (!file && !text) return;
    if (!file && inline && !control) {
      pendingKind = "paste";
      return;
    }
    event.preventDefault();
    flushBeforeOperation();
    setControl(false);
    if (file && onImage) onImage(file);
    else emitText("paste", text);
  });
  function detach() {
    for (const [type, callback] of bindings) textarea.removeEventListener(type, callback);
    if (pending !== null) cancel(pending);
  }
  detach.sendKey = key => {
    if (composing) return;
    dispatchKey({ kind: "key", key });
  };
  detach.toggleControl = () => {
    if (composing || flushBeforeOperation() === false) return;
    setControl(!control);
  };
  detach.setInline = enabled => {
    if (!textarea.value && !composing && pending === null) {
      inline = enabled;
      editing = false;
    }
  };
  detach.reset = () => {
    if (pending !== null) cancel(pending);
    pending = null;
    pendingKind = "text";
    composing = editing = inline = false;
    textarea.value = "";
    onPreedit?.(false);
    setControl(false);
  };
  detach.isComposing = () => composing;
  detach.paste = text => {
    if (composing || pasteRoute(text) !== "direct") return false;
    if (inline) {
      setControl(false);
      textarea.setRangeText(text, textarea.selectionStart, textarea.selectionEnd, "end");
      pendingKind = "paste";
      editing = true;
      onPreedit?.(true);
      return true;
    }
    if (flushBeforeOperation() === false) return false;
    setControl(false);
    return emitText("paste", text);
  };
  detach.clearControl = () => setControl(false);
  return detach;
}
