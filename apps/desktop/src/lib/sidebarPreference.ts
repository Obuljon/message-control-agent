// Persists the workspace sidebar's collapsed/expanded preference locally,
// alongside the theme preference. Presentation state only.

export const SIDEBAR_COLLAPSED_KEY = "walle-sidebar-collapsed";

type PreferenceStore = Pick<Storage, "getItem" | "setItem">;

export function readSidebarCollapsed(store: PreferenceStore): boolean {
  try {
    return store.getItem(SIDEBAR_COLLAPSED_KEY) === "true";
  } catch {
    // Storage can be unavailable; the expanded sidebar is the safe default.
    return false;
  }
}

export function writeSidebarCollapsed(
  store: PreferenceStore,
  collapsed: boolean,
): void {
  try {
    store.setItem(SIDEBAR_COLLAPSED_KEY, collapsed ? "true" : "false");
  } catch {
    // A preference that cannot be saved only resets to expanded next launch.
  }
}
