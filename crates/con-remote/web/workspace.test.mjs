import assert from "node:assert/strict";
import test from "node:test";
import { findSurface, readWorkspace, sessionTitle, surfaceCaption } from "./workspace.mjs";

const first = { id: "first", title: "Review", can_control: false };
const second = { id: "second", title: "Codex", can_control: true };
const layout = (tabs) => ({ windows: [{ id: "desktop", tabs }] });
const tab = (id, surfaces) => ({ id, panes: [{ id: "pane", surfaces }] });

test("navigation follows the same surface across a move", () => {
  const before = layout([tab("old", [first, second])]);
  assert.equal(findSurface(before).surface.id, first.id);
  assert.equal(findSurface(before, second.id).tab.id, "old");
  const after = layout([tab("old", [first]), tab("new", [second])]);
  const selected = findSurface(after, second.id);
  assert.equal(selected.tab.id, "new");
  assert.equal(selected.surface.id, second.id);
  assert.equal(findSurface(layout([tab("old", [first])]), second.id), null);
});

test("denied inventory cannot be mistaken for an empty live workspace", async () => {
  const result = await readWorkspace({
    fetchImpl: async (path, options) => {
      assert.equal(path, "/api/workspace");
      assert.equal(options.method, "POST");
      assert.equal(options.credentials, "same-origin");
      return new Response(null, { status: 401 });
    },
  });
  assert.deepEqual(result, { status: 401, workspace: null });
});


test("an edge sign-in redirect stops the inventory fetch before credentials can follow it", async () => {
  const result = await readWorkspace({
    fetchImpl: async (path, options) => {
      assert.equal(path, "/api/workspace");
      assert.equal(options.redirect, "manual");
      return { type: "opaqueredirect", ok: false, status: 0 };
    },
  });
  assert.deepEqual(result, { status: 0, workspace: null, signInRequired: true });
});

test("desktop distinguishes device recovery from upstream authentication", async () => {
  const read = (status, body) => readWorkspace({
    fetchImpl: async () => Response.json(body, { status }),
  });
  assert.equal((await read(401, { connection_error: "sign_in_required" })).signInRequired, true);
  assert.equal((await read(401, { connection_error: "credential_missing" })).pairingRequired, "credential_missing");
  assert.equal((await read(403, {})).pairingRequired, undefined);
});

test("path-only session titles retain the project name and directory context", () => {
  assert.deepEqual(sessionTitle("/Users/wei/dev/team/con/"), {
    name: "con", location: "…/dev/team", path: "/Users/wei/dev/team/con/",
  });
  assert.deepEqual(sessionTitle("C:\\src\\应用"), {
    name: "应用", location: "C:/src", path: "C:\\src\\应用",
  });
  assert.deepEqual(sessionTitle("claude / review"), { name: "claude / review" });
  assert.deepEqual(sessionTitle("/"), { name: "/" });
});

test("surface captions keep task names separate from shell commands and follow cwd changes", () => {
  const surface = { title: "Ducter 个人 AI 系统设计", directory: "~/dev/ducter" };
  const tab = { title: "ducter: '/Applications/con Beta.app/Contents/MacOS/con-cli'" };
  const entry = { surface, tab };
  assert.deepEqual(surfaceCaption(entry.surface), {
    name: surface.title, location: "~/dev/ducter", path: "~/dev/ducter",
  });
  surface.directory = "~/dev/ducter/.worktrees/修复";
  assert.equal(surfaceCaption(surface).location, surface.directory);
  surface.directory = "~/dev/ducter/.worktrees/feature/mobile/通知";
  assert.equal(surfaceCaption(surface).location, "…/feature/mobile/通知");
  delete surface.directory;
  assert.deepEqual(surfaceCaption(surface), { name: surface.title });
});

test("directory-only shells use the current project once, including Windows paths", () => {
  assert.deepEqual(surfaceCaption({ title: "~/old", directory: "~/dev/new" }),
    { name: "new", location: "~/dev", path: "~/dev/new" });
  assert.equal(surfaceCaption({ title: "Terminal", directory: "C:\\src\\应用" }).name, "应用");
});
