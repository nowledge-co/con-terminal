/** The desktop never changes focus in response to reading this inventory. */
export async function readWorkspace({ signal, fetchImpl = fetch } = {}) {
  const response = await fetchImpl("/api/workspace", {
    method: "POST",
    credentials: "same-origin",
    redirect: "manual",
    cache: "no-store",
    signal,
  });
  if (response.type === "opaqueredirect") return { status: 0, workspace: null, signInRequired: true };
  if (!response.ok) {
    const result = { status: response.status, workspace: null };
    if (response.status === 401 && response.headers.get("content-type")?.includes("application/json")) {
      const body = await response.json().catch(() => null);
      if (body?.connection_error === "sign_in_required") result.signInRequired = true;
      if (["credential_missing", "grant_not_valid"].includes(body?.connection_error)) {
        result.pairingRequired = body.connection_error;
      }
    }
    return result;
  }
  const workspace = await response.json();
  if (!Array.isArray(workspace.windows)) throw new Error("Invalid workspace response");
  return { status: response.status, workspace };
}

/** Resolve by identity, keeping window/tab/pane context for presentation.
 * A disappeared selection returns null instead of retargeting any key input
 * to a terminal that occupies the old position. */
export function findSurface(workspace, selectedId = null) {
  for (const window of workspace.windows) {
    for (const tab of window.tabs) {
      for (const pane of tab.panes) {
        for (const surface of pane.surfaces) {
          if (selectedId === null || surface.id === selectedId) {
            return { window, tab, pane, surface };
          }
        }
      }
    }
  }
  return null;
}

/** A path title leads with the directory name and keeps its context separately. */
export function sessionTitle(title, fallback = "Terminal") {
  if (!title) return { name: fallback };
  if (!/^(?:\/|~\/|[a-z]:[\\/]|\\\\)/i.test(title)) return { name: title };
  const parts = title.replaceAll("\\", "/").split("/").filter(Boolean);
  const name = parts.at(-1);
  if (!name || name === "~" || /^[a-z]:$/i.test(name)) return { name: title };
  const parents = parts.slice(0, -1);
  const location = parents.length > 2
    ? `…/${parents.slice(-2).join("/")}`
    : (title.startsWith("/") ? "/" : title.startsWith("\\\\") ? "//" : "") + parents.join("/");
  return { name, location, path: title };
}

// Titles describe tasks. Only the selected terminal can supply its working directory.
export function surfaceCaption(surface) {
  const title = sessionTitle(surface.title);
  const path = surface.directory;
  if (!path) return { name: title.name };
  const directory = sessionTitle(path);
  const name = title.path || title.name === "Terminal" ? directory.name : title.name;
  const location = name === directory.name ? directory.location
    : path.length > 32 && directory.location ? directory.location + "/" + directory.name : path;
  return { name, location, path };
}
