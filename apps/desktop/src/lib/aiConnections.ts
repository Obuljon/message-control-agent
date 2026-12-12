import type { MessageKey } from "./i18n";
import type { AiConnection, AiHealthState, AiPricingTier, AiProviderPreset } from "./runtime";

export type ConnectionForm = {
  label: string;
  apiKey: string;
  endpoint: string;
  model: string;
  enabled: boolean;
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
    };
  }
  return {
    label: preset?.name ?? "",
    apiKey: "",
    endpoint: preset?.endpoint_editable ? preset.base_url : "",
    model: preset?.suggested_model ?? "",
    enabled: true,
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
