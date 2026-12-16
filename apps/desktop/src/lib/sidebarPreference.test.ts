import { describe, expect, it } from "vitest";
import {
  SIDEBAR_COLLAPSED_KEY,
  readSidebarCollapsed,
  writeSidebarCollapsed,
} from "./sidebarPreference";

function memoryStore(initial: Record<string, string> = {}) {
  const values = new Map(Object.entries(initial));
  return {
    values,
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => {
      values.set(key, value);
    },
  };
}

const failingStore = {
  getItem: () => {
    throw new Error("storage unavailable");
  },
  setItem: () => {
    throw new Error("storage unavailable");
  },
};

describe("sidebar preference", () => {
  it("defaults to expanded when nothing is stored", () => {
    expect(readSidebarCollapsed(memoryStore())).toBe(false);
  });

  it("round-trips the collapsed and expanded states", () => {
    const store = memoryStore();
    writeSidebarCollapsed(store, true);
    expect(store.values.get(SIDEBAR_COLLAPSED_KEY)).toBe("true");
    expect(readSidebarCollapsed(store)).toBe(true);
    writeSidebarCollapsed(store, false);
    expect(readSidebarCollapsed(store)).toBe(false);
  });

  it("treats unexpected stored values as expanded", () => {
    expect(readSidebarCollapsed(memoryStore({ [SIDEBAR_COLLAPSED_KEY]: "yes" }))).toBe(false);
  });

  it("falls back to expanded when storage is unavailable", () => {
    expect(readSidebarCollapsed(failingStore)).toBe(false);
    expect(() => writeSidebarCollapsed(failingStore, true)).not.toThrow();
  });
});
