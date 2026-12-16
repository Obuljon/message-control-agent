import type { MessageKey } from "./i18n";
import type { AiConnection, AiHealthState, AiPricingTier, AiProviderPreset } from "./runtime";

export type ConnectionForm = {
  label: string;
  apiKey: string;
  endpoint: string;
  model: string;
  enabled: boolean;
  maxConcurrent: number;
};

/** Form values for a new connection of `preset`, or for editing `connection`. */
export function initialConnectionForm(
  preset: AiProviderPreset | null,
  connection?: AiConnection,
): ConnectionForm {
  if (connection) {
    return {
      label: connection.label,
      apiKey: "",
      endpoint: connection.endpoint,
      model: connection.model,
      enabled: connection.enabled,
      maxConcurrent: connection.max_concurrent,
    };
  }
  return {
    label: preset?.name ?? "",
    apiKey: "",
    endpoint: preset?.endpoint_editable ? preset.base_url : "",
    model: preset?.suggested_model ?? "",
    enabled: true,
    maxConcurrent: 1,
  };
}

const GROUP_ORDER: { pricing: AiPricingTier; title: MessageKey }[] = [
  { pricing: "free", title: "Free API keys" },
  { pricing: "free_trial", title: "Free credits or trial" },
  { pricing: "local", title: "On this computer" },
  { pricing: "paid", title: "Paid providers and custom endpoints" },
];

/** Presets grouped by pricing, free first, keeping catalog order inside. */
export function groupPresets(presets: AiProviderPreset[]) {
  return GROUP_ORDER.map((group) => ({
    ...group,
    presets: presets.filter((preset) => !preset.retired && preset.pricing === group.pricing),
  })).filter((group) => group.presets.length > 0);
}

const HEALTH_LABEL: Record<AiHealthState, MessageKey> = {
  ready: "Working",
  rate_limited: "Limit reached",
  key_rejected: "Key rejected",
  unreachable: "Unreachable",
  error: "Error",
};

export function healthLabel(state: AiHealthState): MessageKey {
  return HEALTH_LABEL[state];
}

/** The AI mode of one chat, from the owner's access settings. */
export function chatAiMode(
  access: { enabled: boolean; chats: string[]; auto_chats: string[] } | null,
  accountId: string,
  chatId: string,
): "off" | "suggest" | "auto" {
  if (!access) return "off";
  const key = `${accountId}:${chatId}`;
  if (access.auto_chats.includes(key)) return "auto";
  if (access.chats.includes(key)) return "suggest";
  return "off";
}

/**
 * Whether "reply to everyone" covers a chat: a one-to-one chat whose AI mode
 * the owner never chose. Rust re-checks this, and that the other side is a
 * real person, before every reply.
 */
export function coveredByEveryone(
  access: {
    enabled: boolean;
    chats: string[];
    auto_chats: string[];
    off_chats?: string[];
    auto_reply: { enabled: boolean; everyone?: boolean };
  } | null,
  accountId: string,
  chatId: string,
  kind: string,
): boolean {
  if (!access?.enabled || !access.auto_reply.enabled || !access.auto_reply.everyone) return false;
  if (kind !== "direct" || !(Number(chatId) > 0)) return false;
  const key = `${accountId}:${chatId}`;
  return (
    !access.chats.includes(key) &&
    !access.auto_chats.includes(key) &&
    !(access.off_chats ?? []).includes(key)
  );
}

/** Keeps the newest copy of each decision (by code), open ones first. */
export function mergeDecision<T extends { code: number; status: string; created_ms: number }>(
  list: T[],
  next: T,
): T[] {
  const merged = [next, ...list.filter((item) => item.code !== next.code)];
  return merged.sort(
    (a, b) => Number(b.status === "open") - Number(a.status === "open") || b.created_ms - a.created_ms,
  );
}

/** Parallel requests a connection may run (ADR-0036). */
export const MIN_CONCURRENT = 1;
export const MAX_CONCURRENT = 8;

/** A typed parallel-request count, kept within 1-8. */
export function clampConcurrent(value: number): number {
  if (!Number.isFinite(value)) return MIN_CONCURRENT;
  return Math.min(MAX_CONCURRENT, Math.max(MIN_CONCURRENT, Math.round(value)));
}

/** Whole seconds left in a cooldown, or 0 when it is over. */
export function cooldownSecondsLeft(untilMs: number | null, nowMs: number): number {
  if (untilMs === null) return 0;
  return Math.max(0, Math.ceil((untilMs - nowMs) / 1000));
}
