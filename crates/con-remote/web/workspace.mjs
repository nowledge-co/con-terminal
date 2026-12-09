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
  if (!response.ok) return { status: response.status, workspace: null };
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
