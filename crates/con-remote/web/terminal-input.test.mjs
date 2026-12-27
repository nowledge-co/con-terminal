import assert from "node:assert/strict";
import { test } from "node:test";
import { bindTerminalInput, inlineEditing, terminalKey, pasteRoute, readPaste } from "./terminal-input.mjs";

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

test("automatic inline editing is scoped to Apple touch agent prompts", () => {
  const claude = { asset: "claude.svg" };
  assert.equal(inlineEditing("auto", true, claude), true);
  assert.equal(inlineEditing("auto", true, { asset: "codex.svg" }), true);
  assert.equal(inlineEditing("auto", true, undefined), false);
  assert.equal(inlineEditing("auto", false, claude), false);
  assert.equal(inlineEditing("live", true, claude), false);
  assert.equal(inlineEditing("inline", false), true);
});

test("inline dictation keeps native deletion and replacement across frames until Return", () => {
  const f = fixture();
  f.stop.setInline(true);
  for (const [type, value] of [
    ["insertText", "请"], ["insertText", "请看北京"],
    ["deleteContentBackward", "请看北"], ["deleteContentBackward", "请看"],
    ["deleteContentBackward", ""], ["insertText", "请看背景"],
    ["insertReplacementText", "请看背景和背景"],
  ]) {
    assert.equal(f.send("beforeinput", { inputType: type }), false);
    f.field.value = value;
    f.send("input", { inputType: type });
    f.tick();
    assert.equal(f.field.value, value);
    assert.deepEqual(f.ops, []);
  }
  assert.equal(f.send("beforeinput", { inputType: "insertParagraph" }), true);
  f.tick();
  assert.deepEqual(f.ops, [{ kind: "text", text: "请看背景和背景" }, { kind: "key", key: "Enter" }]);
  assert.equal(f.field.value, "");
});

test("inline marked commits stay editable and do not leak into the next session", () => {
  const f = fixture();
  f.stop.setInline(true);
  f.send("compositionstart");
  f.field.value = "输入";
  f.stop.sendKey("Enter");
  f.send("compositionend");
  f.tick();
  assert.equal(f.send("keydown", { key: "Backspace" }), false);
  f.stop.reset();
  f.stop.sendKey("Enter");
  assert.deepEqual(f.ops, [{ kind: "key", key: "Enter" }]);
});

test("rejected inline text never submits the previous terminal prompt", () => {
  const f = fixture();
  f.stop.setInline(true);
  f.field.value = "bad\x1b";
  f.send("input", { inputType: "insertText" });
  f.stop.sendKey("Enter");
  assert.deepEqual(f.rejects, ["bad\x1b"]);
  assert.deepEqual(f.ops, []);
});

test("inline paste keeps paste policy and toolbar Return sends the revised value once", () => {
  const f = fixture();
  f.stop.setInline(true);
  assert.equal(f.send("paste", { clipboardData: { getData: () => "initial" } }), false);
  f.field.value = "initial";
  f.send("input", { inputType: "insertFromPaste" });
  f.field.value = "edited";
  f.send("input", { inputType: "insertReplacementText" });
  f.tick();
  assert.deepEqual(f.ops, []);
  f.stop.sendKey("Enter");
  assert.deepEqual(f.ops, [{ kind: "paste", text: "edited" }, { kind: "key", key: "Enter" }]);
});

test("live input still forwards each key while inline shortcuts commit text first", () => {
  const f = fixture();
  f.field.value = "x";
  f.send("input", { inputType: "insertText" });
  assert.equal(f.field.value, "");
  f.stop.setInline(true);
  f.field.value = "修正";
  f.send("input", { inputType: "insertText" });
  f.stop.sendKey("Tab");
  assert.deepEqual(f.ops, [{ kind: "text", text: "x" }, { kind: "text", text: "修正" }, { kind: "key", key: "Tab" }]);
});

test("shortcut reads a single clipboard representation and stages an image only on demand", async () => {
  const image = new Blob(["pixels"], { type: "image/png" });
  const item = { types: ["image/png"], getType: async () => image };
  const text = { types: ["text/plain"], getType: async () => new Blob(["你好"]) };
  assert.deepEqual(await readPaste({ read: async () => [item, text] }), { text: "你好" });
  assert.equal((await readPaste({ read: async () => [item] })).image, image);
  assert.deepEqual(await readPaste({ readText: async () => "legacy" }), { text: "legacy" });
  await assert.rejects(readPaste({ readText: async () => { throw Error("denied"); } }));
});

test("Paste never submits Return or treats clipboard contents as a Ctrl chord", () => {
  const f = fixture();
  f.stop.toggleControl();
  assert.equal(f.stop.paste("c"), true);
  for (const [text, route] of [["", "empty"], ["a\nb", "review"], ["run\r", "review"],
    ["a\tb", "review"], ["\x1b[201~", "unsafe"], ["中".repeat(14000), "large"]]) {
    assert.equal(pasteRoute(text), route);
    assert.equal(f.stop.paste(text), false);
  }
  f.send("compositionstart");
  assert.equal(f.stop.paste("ignored"), false);
  assert.deepEqual(f.ops, [{ kind: "paste", text: "c" }]);
  f.stop();
});

test("inline dictation keeps the local edit and inserts at the selection", () => {
  const f = fixture();
  f.stop.setInline(true);
  f.field.value = "中x文";
  f.field.selectionStart = 1;
  f.field.selectionEnd = 2;
  f.field.setRangeText = (text, a, b) => {
    f.field.value = f.field.value.slice(0, a) + text + f.field.value.slice(b);
  };
  assert.equal(f.stop.paste("间"), true);
  assert.equal(f.field.value, "中间文");
  assert.deepEqual(f.ops, []);
  f.stop.sendKey("ArrowUp");
  assert.deepEqual(f.ops[0], { kind: "paste", text: "中间文" });
  f.stop();
});
