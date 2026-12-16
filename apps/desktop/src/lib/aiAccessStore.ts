// Shared Telegram AI access state, so the top-bar auto-reply switch, the AI
// Models page and the Chats page always show the same values.

import { useEffect, useSyncExternalStore } from "react";
import { getTelegramAiAccess, type TelegramAiAccess } from "./runtime";

type Listener = () => void;

export function createAiAccessStore(load: () => Promise<TelegramAiAccess>) {
  let current: TelegramAiAccess | null = null;
  let loading: Promise<void> | null = null;
  const listeners = new Set<Listener>();

  const set = (next: TelegramAiAccess | null) => {
    current = next;
    listeners.forEach((listener) => listener());
  };

  return {
    get: () => current,
    set,
    subscribe(listener: Listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    /** Loads once; later calls reuse the result unless `force` is set. */
    load(force = false) {
      if (loading && !force) return loading;
      loading = load()
        .then(set)
        .catch(() => set(null));
      return loading;
    },
  };
}

export const aiAccessStore = createAiAccessStore(getTelegramAiAccess);

export function useTelegramAiAccess(): [TelegramAiAccess | null, (next: TelegramAiAccess) => void] {
  const access = useSyncExternalStore(aiAccessStore.subscribe, aiAccessStore.get, aiAccessStore.get);
  useEffect(() => {
    void aiAccessStore.load();
  }, []);
  return [access, aiAccessStore.set];
}
