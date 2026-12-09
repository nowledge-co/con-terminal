import assert from "node:assert/strict";
import { test } from "node:test";
import { bindTerminalInput, terminalKey } from "./terminal-input.mjs";

function fixture() {
  const field = new EventTarget();
  field.value = "";
  const ops = [];
  const images = [];
  const rejects = [];
  const callbacks = new Set();
  const stop = bindTerminalInput(field, {
    onInput: value => ops.push(value),
    onImage: value => images.push(value),
    onRejected: value => rejects.push(value),
    schedule: callback => (callbacks.add(callback), callback),
    cancel: callback => callbacks.delete(callback),
  });
  const send = (type, flags = {}) => {
    const event = Object.assign(new Event(type, { cancelable: true }), flags);
    field.dispatchEvent(event);
    return event.defaultPrevented;
  };
  const tick = () => {
    for (const callback of [...callbacks]) {
      callbacks.delete(callback);
      callback();
    }
  };
  return { field, ops, images, rejects, send, tick, stop };
}

test("IME commits once when final input follows compositionend", () => {
  const f = fixture();
  f.send("compositionstart");
  f.field.value = "ni";
  f.send("input", { isComposing: true });
  assert.equal(f.send("keydown", { key: "Enter", isComposing: true }), false);
  f.tick();
  assert.deepEqual(f.ops, []);
  f.send("compositionend");
  f.field.value = "你";
  f.send("input", { inputType: "insertText" });
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "你" }]);
  f.stop();
});

test("IME commits once when final input precedes compositionend", () => {
  const f = fixture();
  f.send("compositionstart");
  f.field.value = "你好";
  f.send("input", { isComposing: false });
  f.send("compositionend");
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "你好" }]);
});

test("a software Enter flushes pending text without adding a newline", () => {
  const f = fixture();
  f.field.value = "status";
  f.send("input", { inputType: "insertText" });
  assert.equal(f.send("beforeinput", { inputType: "insertLineBreak" }), true);
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "status" }, { kind: "key", key: "Enter" }]);
});

test("paste keeps newlines and images separate and rejects terminal escapes", () => {
  const f = fixture();
  const clipboardData = text => ({ files: [], getData: () => text });
  f.send("paste", { clipboardData: clipboardData("first\nsecond") });
  f.send("paste", { clipboardData: clipboardData("\x1b[201~") });
  const image = { type: "image/png", size: 4 };
  f.send("paste", { clipboardData: { files: [image], getData: () => "unused" } });
  assert.deepEqual(f.ops, [{ kind: "paste", text: "first\nsecond" }]);
  assert.deepEqual(f.images, [image]);
  assert.deepEqual(f.rejects, ["\x1b[201~"]);
});

test("terminal control keys preserve modifiers and clipboard keys stay local", () => {
  assert.deepEqual(terminalKey({ key: "c", ctrlKey: true }), {
    kind: "key", key: "c", modifiers: { ctrl: true, alt: false, shift: false, meta: false },
  });
  assert.equal(terminalKey({ key: "v", ctrlKey: true }), null);
  assert.equal(terminalKey({ key: "c", metaKey: true }), null);
  assert.equal(terminalKey({ key: "€", ctrlKey: true, altKey: true, getModifierState: () => true }), null);
});

test("a toolbar key does not overtake committed text or an active composition", () => {
  const f = fixture();
  f.send("compositionstart");
  f.field.value = "ni";
  f.stop.sendKey("Enter");
  assert.deepEqual(f.ops, []);
  f.field.value = "你";
  f.send("compositionend");
  f.stop.sendKey("Enter");
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "你" }, { kind: "key", key: "Enter" }]);
});

test("one-shot Control flushes older text, modifies only the next key and does not alter paste or IME", () => {
  const f = fixture();
  f.field.value = "before";
  f.send("input", { inputType: "insertText" });
  f.stop.toggleControl();
  f.field.value = "C";
  f.send("input", { inputType: "insertText" });
  f.tick();
  f.stop.sendKey("Enter");

  f.stop.toggleControl();
  f.send("paste", { clipboardData: { files: [], getData: () => "c" } });
  f.stop.toggleControl();
  f.send("compositionstart");
  f.field.value = "你";
  f.send("compositionend");
  f.tick();

  f.stop.toggleControl();
  f.stop.clearControl();
  f.stop.sendKey("Escape");
  assert.deepEqual(f.ops, [
    { kind: "text", text: "before" },
    { kind: "key", key: "c", modifiers: { ctrl: true } },
    { kind: "key", key: "Enter" },
    { kind: "paste", text: "c" },
    { kind: "text", text: "你" },
    { kind: "key", key: "Escape" },
  ]);
});

test("Return still sends once when a software keyboard has already inserted a newline", () => {
  const f = fixture();
  f.field.value = "status\n";
  f.send("input", { inputType: "insertParagraph" });
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "status" }, { kind: "key", key: "Enter" }]);
  assert.equal(f.field.value, "");
});
