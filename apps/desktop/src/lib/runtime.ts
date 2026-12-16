import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { RuntimeSettings, RuntimeStatus } from "./status";

export type MaxAccountStatus = {
  configured: boolean;
  state:
    | "credential_saved"
    | "connected"
    | "auth_required"
    | "permission_denied"
    | "unavailable"
    | "failed";
};

export type TelegramStatus = {
  integration: "official_tdlib";
  native_transport: "library_unavailable" | "library_available";
  native_client: "not_checked" | "verified" | "verification_failed";
  tdlib_version: string | null;
  credential_vault: "available" | "unavailable";
  protected_storage: "starting" | "available" | "unavailable";
  application_config: "available" | "configuration_unavailable";
  security_ready: boolean;
  state:
    | "disabled"
    | "waiting_for_storage"
    | "ready_for_authorization"
    | "blocked"
    | "stopped";
  authorization: "required" | "disabled";
  debug_build: boolean;
  authorization_opt_in_present: boolean;
  authorization_enabled: boolean;
  authorization_ready: boolean;
  authorization_blocked_reason: string | null;
  authenticated: boolean;
  account: string | null;
  capabilities: [
    "user_authorization",
    "chat_discovery",
    "incoming_updates",
    "authorized_text",
  ];
  message: string;
  supervisor_state: "disabled" | "starting" | "running" | "stopped" | "failed";
  last_initialization_failure_category: string | null;
};

export type TelegramAuthState =
  | "wait_tdlib_parameters"
  | "wait_encryption_key"
  | "wait_phone_number"
  | "wait_code"
  | "wait_password"
  | "wait_email_address"
  | "wait_email_code"
  | "wait_other_device_confirmation"
  | "wait_registration"
  | "wait_premium_purchase"
  | "ready"
  | "logging_out"
  | "closing"
  | "closed"
  | "failed";

export type TelegramConnectionState =
  | "disconnected"
  | "waiting_for_network"
  | "connecting_to_proxy"
  | "connecting"
  | "updating"
  | "ready";

export type TelegramAuthorizationStatus = {
  account_id: string;
  state: TelegramAuthState;
  qr_link: string | null;
  connection_state: TelegramConnectionState;
  message: string;
  runtime_initialized: boolean;
  client_registered: boolean;
  update_receiver_active: boolean;
  supervisor_state: string;
  last_initialization_failure_category: string | null;
  initialization_stage: string | null;
  initialization_correlation_id: string | null;
  initialization_response_type: string | null;
  initialization_tdlib_error_code: number | null;
  initialization_error_category: string | null;
  initialization_first_authorization_state: TelegramAuthState | null;
  initialization_next_authorization_state: TelegramAuthState | null;
  initialization_elapsed_ms: number | null;
};

export type TelegramAccountInfo = {
  user_id: string;
  first_name: string;
  last_name: string | null;
  username: string | null;
  phone_number: string | null;
  is_premium: boolean;
};

export type TelegramAccountSummary = {
  account_id: string;
  label: string;
  state: TelegramAuthState;
  connection_state: TelegramConnectionState;
  authenticated: boolean;
  message: string | null;
};

export type TelegramClientChat = {
  account_id: string;
  chat_id: string;
  title: string;
  kind: "direct" | "group" | "channel" | "unknown";
  unread_count: number;
  /** Profile photo metadata; null when the chat has no photo. */
  photo?: {
    unique_id: string | null;
    minithumbnail: { width: number; height: number; jpeg_base64: string } | null;
  } | null;
};

export type TelegramMessageKind =
  | "text"
  | "photo"
  | "document"
  | "voice"
  | "audio"
  | "video"
  | "video_note"
  | "animation"
  | "sticker"
  | "unsupported";

/** Display-only media metadata from the Rust adapter; never a local path. */
export type TelegramMedia = {
  file: { file_id: number; size_bytes: number | null } | null;
  width: number | null;
  height: number | null;
  duration_seconds: number | null;
  mime_type: string | null;
  title: string | null;
  performer: string | null;
  minithumbnail: { width: number; height: number; jpeg_base64: string } | null;
  waveform: number[] | null;
  has_caption: boolean;
};

export type TelegramClientMessage = {
  message_id: string;
  chat_id: string;
  sender_id: string;
  text: string;
  timestamp_ms: number;
  outgoing: boolean;
  kind: TelegramMessageKind;
  media_name: string | null;
  media?: TelegramMedia | null;
  reply_to_message_id: string | null;
};

export type SyntheticAuthorizationState =
  | "not_configured"
  | "waiting_phone_number"
  | "waiting_code"
  | "ready"
  | "disconnected";

export type SyntheticTelegramAccount = {
  id: string;
  label: string;
  authorization: SyntheticAuthorizationState;
  synthetic: true;
};

export type SyntheticChat = {
  id: string;
  account_id: string;
  title: string;
  preview: string;
};

export type SyntheticMessage = {
  id: string;
  chat_id: string;
  sender: string;
  body: string;
  direction: "inbound" | "outbound";
  synthetic: true;
};

export type SyntheticAuthorizationStatus = {
  account_id: string;
  authorization: SyntheticAuthorizationState;
  message: string;
};

export type AiProviderKind = "mock" | "ollama" | "open_ai_compatible";
export type AiPricingTier = "free" | "free_trial" | "paid" | "local";

export type AiProviderPreset = {
  id: string;
  name: string;
  kind: AiProviderKind;
  base_url: string;
  models_url: string | null;
  key_url: string;
  requires_api_key: boolean;
  endpoint_editable: boolean;
  pricing: AiPricingTier;
  free_tier_data_use_warning: boolean;
  suggested_model: string;
  /** Set when the provider shut the service down; it cannot be added or used. */
  retired: string | null;
};

export type AiHealthState = "ready" | "rate_limited" | "key_rejected" | "unreachable" | "error";

export type AiConnection = {
  id: string;
  label: string;
  preset_id: string;
  provider_name: string;
  kind: AiProviderKind;
  pricing: AiPricingTier;
  endpoint: string;
  model: string;
  enabled: boolean;
  priority: number;
  requires_api_key: boolean;
  api_key_configured: boolean;
  free_tier_data_use_warning: boolean;
  health: { state: AiHealthState; message: string; checked_at_ms: number } | null;
  /** Set when the provider shut the service down; only deletion is possible. */
  retired: string | null;
  /** Parallel requests allowed on this connection (ADR-0036, 1-8). */
  max_concurrent: number;
  busy: number;
  cooldown_until_ms: number | null;
  cooldown_until_owner: boolean;
};

/** Live load of one AI connection (ADR-0036). */
export type AiPoolUsage = {
  id: string;
  max_concurrent: number;
  busy: number;
  cooldown_until_ms: number | null;
  cooldown_until_owner: boolean;
};

export type AiConnectionInput = {
  label: string;
  preset_id: string;
  endpoint: string;
  model: string;
  enabled: boolean;
  max_concurrent: number;
};

export type AiCompletion = {
  text: string;
  model: string;
  connection_id: string;
  connection_label: string;
  skipped: { label: string; reason: string }[];
  /** Time spent waiting for a free AI connection. */
  waited_ms: number;
};

export type AutoReplySettings = {
  enabled: boolean;
  delay_seconds: number;
  marker: boolean;
  /** The owner's extra instructions about tone and style (ADR-0030). */
  custom_prompt: string;
  /** Also reply in one-to-one chats whose mode was never chosen. */
  everyone: boolean;
};

export type DecisionSettings = {
  enabled: boolean;
  targets: string[];
  holding_message: string;
  reminder_minutes: number;
  rules: string;
  language: string;
};

export type TelegramAiAccess = {
  enabled: boolean;
  chats: string[];
  auto_chats: string[];
  /** Chats explicitly set to Off; never answered by "reply to everyone". */
  off_chats: string[];
  auto_reply: AutoReplySettings;
  decisions: DecisionSettings;
};

export type TelegramDecision = {
  code: number;
  account_id: string;
  chat_id: string;
  chat_title: string;
  quote: string;
  question: string;
  options: string[];
  created_ms: number;
  status: "open" | "answered" | "expired" | "failed";
  answer: string | null;
  reply_text: string | null;
  detail: string | null;
};

export type TelegramChatAiMode = "off" | "suggest" | "auto";

export type AutoReplyLogEntry = {
  at_ms: number;
  account_id: string;
  chat_id: string;
  chat_title: string | null;
  outcome: "sent" | "asked_owner" | "skipped" | "failed";
  detail: string;
  text: string | null;
  connection_label: string | null;
  model: string | null;
  /** Time the reply waited for a free AI connection (ADR-0036). */
  waited_ms?: number;
};

export type TelegramReplySuggestion = AiCompletion & { context_messages: number };

export type AiRequestStatus = {
  cancelled: boolean;
  message: string;
};

export type TaskSchedule =
  | { type: "one_time"; at: string }
  | { type: "interval"; seconds: number }
  | { type: "daily"; hour: number; minute: number }
  | { type: "weekly"; weekday: number; hour: number; minute: number };

export type TaskAction =
  | { type: "notification"; title: string; body: string }
  | { type: "ai_prompt"; prompt: string }
  | {
      type: "synthetic_messenger";
      account_id: string;
      chat_id: string;
      body: string;
    }
  | {
      /** Conversation task (ADR-0034): AI writes to one person and continues. */
      type: "telegram_mission";
      account_id: string;
      chat_id: string;
      chat_title: string;
      goal: string;
      /** Exact first message; empty lets AI write it. */
      opening: string;
      max_messages: number;
      duration_hours: number;
      /** One follow-up after this many silent hours; 0 = off. */
      nudge_hours: number;
    }
  | {
      /** Check-in (ADR-0037): assign work, track answers, remind the silent. */
      type: "telegram_check_in";
      account_id: string;
      delivery: CheckInDelivery;
      recipients: CheckInRecipient[];
      goal: string;
      /** Exact message; empty lets the AI write it from the goal. */
      message: string;
      check_after_minutes: number;
      reminders: number;
      reminder_interval_minutes: number;
      answer_rule: CheckInAnswerRule;
      close_after_hours: number;
    };

export type CheckInDelivery =
  | { type: "group"; chat_id: string; chat_title: string }
  | { type: "direct" };

export type CheckInRecipient = { user_id: number; name: string };

export type CheckInAnswerRule = "reply_or_message" | "reply_only";

export type CheckInRoundStatus = "open" | "closed" | "failed";

export type CheckInReadState = "unknown" | "read" | "not_read";

export type CheckInRoundRecipient = {
  user_id: number;
  name: string;
  sent_message_id: string | null;
  read: CheckInReadState;
  answered_ms: number | null;
  answer_message_id: string | null;
  answer_text: string | null;
  reminders_sent: number;
  error: string | null;
};

export type CheckInRound = {
  id: string;
  task_id: string;
  task_name: string;
  account_id: string;
  delivery: CheckInDelivery;
  goal: string;
  answer_rule: CheckInAnswerRule;
  status: CheckInRoundStatus;
  text: string | null;
  started_ms: number;
  closes_ms: number;
  next_check_ms: number | null;
  reminders: number;
  reminders_done: number;
  reminder_interval_minutes: number;
  group_message_ids: string[];
  recipients: CheckInRoundRecipient[];
  log: { at_ms: number; detail: string }[];
  error: string | null;
  closed_ms: number | null;
  updated_ms: number;
};

export type TelegramChatMember = {
  user_id: number;
  name: string;
  is_bot: boolean;
  /** The group's owner or an administrator. */
  is_admin: boolean;
};

export type MissionStatus =
  | "active"
  | "paused"
  | "done"
  | "expired"
  | "limit_reached"
  | "stopped"
  | "failed";

export type MissionStepKind =
  | "opened"
  | "replied"
  | "nudged"
  | "asked_owner"
  | "paused"
  | "resumed"
  | "finished"
  | "skipped"
  | "failed"
  | "stopped";

export type MissionStep = {
  at_ms: number;
  kind: MissionStepKind;
  text: string | null;
  detail: string;
};

export type TelegramMission = {
  id: string;
  account_id: string;
  chat_id: string;
  chat_title: string;
  goal: string;
  max_messages: number;
  duration_hours: number;
  nudge_hours: number;
  status: MissionStatus;
  messages_sent: number;
  started_ms: number;
  expires_ms: number;
  nudge_due_ms: number | null;
  last_incoming_id: string | null;
  question: string | null;
  summary: string | null;
  finished_ms: number | null;
  updated_ms: number;
  steps: MissionStep[];
};

export type ScheduledTaskState = "enabled" | "disabled" | "cancelled";

export type ScheduledTask = {
  id: string;
  name: string;
  schedule: TaskSchedule;
  action: TaskAction;
  state: ScheduledTaskState;
  timezone: string;
  next_due_at: string | null;
  revision: number;
  created_at: string;
  updated_at: string;
};

export type TaskRun = {
  id: string;
  task_id: string;
  scheduled_at: string;
  started_at: string;
  completed_at: string | null;
  state: "running" | "succeeded" | "failed" | "cancelled" | "interrupted";
  error: string | null;
};

export type TaskDraft = {
  name: string;
  schedule: TaskSchedule;
  action: TaskAction;
  timezone: string;
  next_due_at: string | null;
  enabled: boolean;
};

export function getRuntimeStatus(): Promise<RuntimeStatus> {
  return invoke<RuntimeStatus>("get_runtime_status");
}

export function getRuntimeSettings(): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("get_runtime_settings");
}

export function setRuntimeSettings(
  settings: RuntimeSettings,
): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("set_runtime_settings", { settings });
}

export function setAutostart(enabled: boolean): Promise<RuntimeSettings> {
  return invoke<RuntimeSettings>("set_autostart", { enabled });
}

export function updateRuntimeStatus(
  command:
    | "pause_automation"
    | "resume_automation"
    | "emergency_stop"
    | "reset_emergency_stop",
): Promise<RuntimeStatus> {
  return invoke<RuntimeStatus>(command);
}

export function saveMaxCredential(
  accountId: string,
  token: string,
): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("save_max_credential", { accountId, token });
}

export function testMaxConnection(
  accountId: string,
): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("test_max_connection", { accountId });
}

export function deleteMaxCredential(
  accountId: string,
): Promise<MaxAccountStatus> {
  return invoke<MaxAccountStatus>("delete_max_credential", { accountId });
}

export function getTelegramStatus(): Promise<TelegramStatus> {
  return invoke<TelegramStatus>("get_telegram_status");
}

export function getTelegramAuthorizationStatus(
  accountId: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>(
    "get_telegram_authorization_status",
    { accountId },
  );
}

export function getTelegramAccountInfo(
  accountId: string,
): Promise<TelegramAccountInfo> {
  return invoke<TelegramAccountInfo>("get_telegram_account_info", { accountId });
}

export function startTelegramAuthorization(
  accountId: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("start_telegram_authorization", {
    accountId,
  });
}

export function requestTelegramQr(
  accountId: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("request_telegram_qr", {
    accountId,
  });
}

export function submitTelegramPhone(
  accountId: string,
  phoneNumber: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("submit_telegram_phone", {
    accountId,
    phoneNumber,
  });
}

export function submitTelegramCode(
  accountId: string,
  code: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("submit_telegram_code", {
    accountId,
    code,
  });
}

export function submitTelegramPassword(
  accountId: string,
  password: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("submit_telegram_password", {
    accountId,
    password,
  });
}

export function cancelTelegramAuthorization(
  accountId: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("cancel_telegram_authorization", {
    accountId,
  });
}

export function logoutTelegramAccount(
  accountId: string,
): Promise<TelegramAuthorizationStatus> {
  return invoke<TelegramAuthorizationStatus>("logout_telegram_account", {
    accountId,
  });
}

export function removeTelegramAccount(accountId: string): Promise<void> {
  return invoke<void>("remove_telegram_account", { accountId });
}

export function getTelegramAccounts(): Promise<TelegramAccountSummary[]> {
  return invoke<TelegramAccountSummary[]>("get_telegram_accounts");
}

export function createTelegramAccount(
  label: string,
): Promise<TelegramAccountSummary> {
  return invoke<TelegramAccountSummary>("create_telegram_account", { label });
}

export function getTelegramChats(
  accountId: string,
  query?: string,
): Promise<TelegramClientChat[]> {
  return invoke<TelegramClientChat[]>("get_telegram_chats", {
    accountId,
    query: query?.trim() || null,
  });
}

export function getTelegramMessages(
  accountId: string,
  chatId: string,
  fromMessageId?: string,
): Promise<TelegramClientMessage[]> {
  return invoke<TelegramClientMessage[]>("get_telegram_messages", {
    accountId,
    chatId,
    fromMessageId: fromMessageId ?? null,
  });
}

/** Emitted by the desktop shell when TDLib reports new messages. */
export const TELEGRAM_MESSAGES_EVENT = "telegram:messages";

export type TelegramMessagesEvent = {
  account_id: string;
  messages: TelegramClientMessage[];
};

export function onTelegramMessages(
  handler: (event: TelegramMessagesEvent) => void,
): Promise<UnlistenFn> {
  return listen<TelegramMessagesEvent>(TELEGRAM_MESSAGES_EVENT, (event) =>
    handler(event.payload),
  );
}

/**
 * Bytes of a photo, voice note or audio message. The desktop shell checks that
 * the chat belongs to the account, reads its encrypted cache or downloads the
 * file through TDLib, and returns the bytes as a binary IPC response.
 */
export async function getTelegramMessageMedia(
  accountId: string,
  chatId: string,
  messageId: string,
): Promise<ArrayBuffer> {
  const data = await invoke<ArrayBuffer | number[]>("get_telegram_message_media", {
    accountId,
    chatId,
    messageId,
  });
  return data instanceof ArrayBuffer ? data : new Uint8Array(data).buffer;
}

/** Small profile photo of a chat, as image bytes. */
export async function getTelegramChatPhoto(accountId: string, chatId: string): Promise<ArrayBuffer> {
  const data = await invoke<ArrayBuffer | number[]>("get_telegram_chat_photo", { accountId, chatId });
  return data instanceof ArrayBuffer ? data : new Uint8Array(data).buffer;
}

/** Opens a native save dialog and downloads the document there. Resolves to
 * false when the user cancels the dialog. */
export function saveTelegramDocument(
  accountId: string,
  chatId: string,
  messageId: string,
): Promise<boolean> {
  return invoke<boolean>("save_telegram_document", { accountId, chatId, messageId });
}

export function sendTelegramMessage(
  accountId: string,
  chatId: string,
  body: string,
  replyToMessageId?: string,
): Promise<void> {
  return invoke<void>("send_telegram_message", {
    accountId,
    chatId,
    body,
    replyToMessageId: replyToMessageId ?? null,
  });
}

export function getSyntheticTelegramAccounts(): Promise<
  SyntheticTelegramAccount[]
> {
  return invoke<SyntheticTelegramAccount[]>("get_synthetic_telegram_accounts");
}

export function startSyntheticTelegramAuthorization(
  accountId: string,
): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>(
    "start_synthetic_telegram_authorization",
    { accountId },
  );
}

export function submitSyntheticTelegramPhone(
  accountId: string,
  phone: string,
): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>(
    "submit_synthetic_telegram_phone",
    { accountId, phone },
  );
}

export function submitSyntheticTelegramCode(
  accountId: string,
  code: string,
): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>(
    "submit_synthetic_telegram_code",
    { accountId, code },
  );
}

export function disconnectSyntheticTelegram(
  accountId: string,
): Promise<SyntheticAuthorizationStatus> {
  return invoke<SyntheticAuthorizationStatus>("disconnect_synthetic_telegram", {
    accountId,
  });
}

export function getSyntheticChats(accountId: string): Promise<SyntheticChat[]> {
  return invoke<SyntheticChat[]>("get_synthetic_chats", { accountId });
}

export function getSyntheticMessages(
  accountId: string,
  chatId: string,
): Promise<SyntheticMessage[]> {
  return invoke<SyntheticMessage[]>("get_synthetic_messages", {
    accountId,
    chatId,
  });
}

export function sendSyntheticMessage(
  accountId: string,
  chatId: string,
  body: string,
): Promise<SyntheticMessage> {
  return invoke<SyntheticMessage>("send_synthetic_message", {
    accountId,
    chatId,
    body,
  });
}

export function listAiProviderPresets(): Promise<AiProviderPreset[]> {
  return invoke<AiProviderPreset[]>("list_ai_provider_presets");
}

export function listAiConnections(): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("list_ai_connections");
}

export function createAiConnection(input: AiConnectionInput, apiKey: string): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("create_ai_connection", { input, apiKey });
}

export function updateAiConnection(
  id: string,
  input: AiConnectionInput,
  apiKey: string,
): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("update_ai_connection", { id, input, apiKey });
}

export function deleteAiConnection(id: string): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("delete_ai_connection", { id });
}

export function moveAiConnection(id: string, up: boolean): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("move_ai_connection", { id, up });
}

export function testAiConnection(id: string): Promise<AiConnection[]> {
  return invoke<AiConnection[]>("test_ai_connection", { id });
}

/** Loads model IDs from the provider. Pass the typed key for a new
 * connection, or the connection ID to use its stored key. */
export function fetchAiModels(
  presetId: string,
  endpoint: string,
  apiKey: string,
  connectionId?: string,
): Promise<string[]> {
  return invoke<string[]>("fetch_ai_models", {
    presetId,
    endpoint,
    apiKey,
    connectionId: connectionId ?? null,
  });
}

/** Runs a prompt on one connection, or on all enabled ones in priority order
 * when `connectionId` is omitted. */
/** One earlier playground turn; there is no system role by design. */
export type AiChatTurn = { role: "user" | "assistant"; content: string };

export function completeAiPrompt(
  prompt: string,
  connectionId?: string,
  history: AiChatTurn[] = [],
  requestId?: string,
): Promise<AiCompletion> {
  return invoke<AiCompletion>("complete_ai_prompt", {
    prompt,
    connectionId: connectionId ?? null,
    history,
    requestId: requestId ?? null,
  });
}

export function getAiPoolUsage(): Promise<AiPoolUsage[]> {
  return invoke<AiPoolUsage[]>("get_ai_pool_usage");
}

/** The owner's about.md (ADR-0031) and where the file is. */
export type OwnerAbout = { text: string; path: string };

export function getOwnerAbout(): Promise<OwnerAbout> {
  return invoke<OwnerAbout>("get_owner_about");
}

/** Replaces about.md; empty text removes the file. */
export function setOwnerAbout(text: string): Promise<OwnerAbout> {
  return invoke<OwnerAbout>("set_owner_about", { text });
}

/** Picks a .md/.txt file and copies it into about.md; null when cancelled. */
export function importOwnerAbout(): Promise<OwnerAbout | null> {
  return invoke<OwnerAbout | null>("import_owner_about");
}

/** The owner's note about the person in a chat (ADR-0030); "" when none. */
export function getTelegramChatAiNote(accountId: string, chatId: string): Promise<string> {
  return invoke<string>("get_telegram_chat_ai_note", { accountId, chatId });
}

/** Saves the note; an empty note removes it. Resolves with the stored text. */
export function setTelegramChatAiNote(accountId: string, chatId: string, note: string): Promise<string> {
  return invoke<string>("set_telegram_chat_ai_note", { accountId, chatId, note });
}

/** One item of the owner's answer list for automatic replies (ADR-0029). */
export type AiAnswerEntry = { question: string; answer: string };

export function getAiAnswers(): Promise<AiAnswerEntry[]> {
  return invoke<AiAnswerEntry[]>("get_ai_answers");
}

/** Replaces the whole list; resolves with what was stored (trimmed). */
export function setAiAnswers(entries: AiAnswerEntry[]): Promise<AiAnswerEntry[]> {
  return invoke<AiAnswerEntry[]>("set_ai_answers", { entries });
}

export function getTelegramAiAccess(): Promise<TelegramAiAccess> {
  return invoke<TelegramAiAccess>("get_telegram_ai_access");
}

export function setTelegramAiAccess(enabled: boolean): Promise<TelegramAiAccess> {
  return invoke<TelegramAiAccess>("set_telegram_ai_access", { enabled });
}

export function setTelegramChatAiMode(
  accountId: string,
  chatId: string,
  mode: TelegramChatAiMode,
): Promise<TelegramAiAccess> {
  return invoke<TelegramAiAccess>("set_telegram_chat_ai_mode", { accountId, chatId, mode });
}

export function setTelegramAutoReply(settings: AutoReplySettings): Promise<TelegramAiAccess> {
  return invoke<TelegramAiAccess>("set_telegram_auto_reply", { settings });
}

export function getTelegramAutoReplyLog(): Promise<AutoReplyLogEntry[]> {
  return invoke<AutoReplyLogEntry[]>("get_telegram_auto_reply_log");
}

/** Emitted after every automatic reply attempt (sent, skipped or failed). */
export function onTelegramAutoReply(handler: (entry: AutoReplyLogEntry) => void): Promise<UnlistenFn> {
  return listen<AutoReplyLogEntry>("telegram-auto-reply", (event) => handler(event.payload));
}

export function setTelegramDecisionSettings(settings: DecisionSettings): Promise<TelegramAiAccess> {
  return invoke<TelegramAiAccess>("set_telegram_decision_settings", { settings });
}

export function getTelegramDecisions(): Promise<TelegramDecision[]> {
  return invoke<TelegramDecision[]>("get_telegram_decisions");
}

export function answerTelegramDecision(code: number, answer: string): Promise<TelegramDecision> {
  return invoke<TelegramDecision>("answer_telegram_decision", { code, answer });
}

/** Emitted whenever a decision is created, answered, fails or expires. */
export function onTelegramDecision(handler: (decision: TelegramDecision) => void): Promise<UnlistenFn> {
  return listen<TelegramDecision>("telegram-decision", (event) => handler(event.payload));
}

export function suggestTelegramReply(
  accountId: string,
  chatId: string,
): Promise<TelegramReplySuggestion> {
  return invoke<TelegramReplySuggestion>("suggest_telegram_reply", { accountId, chatId });
}

/** Cancels one playground request by its ID, or every AI request without one. */
export function cancelAiRequest(requestId?: string): Promise<AiRequestStatus> {
  return invoke<AiRequestStatus>("cancel_ai_request", { requestId: requestId ?? null });
}

export function getTasks(): Promise<ScheduledTask[]> {
  return invoke<ScheduledTask[]>("get_tasks");
}

export function createTask(draft: TaskDraft): Promise<ScheduledTask> {
  return invoke<ScheduledTask>("create_task", { draft });
}

export function updateTask(task: ScheduledTask): Promise<ScheduledTask> {
  return invoke<ScheduledTask>("update_task", { task });
}

export function setTaskState(
  taskId: string,
  taskState: ScheduledTaskState,
): Promise<ScheduledTask> {
  return invoke<ScheduledTask>("set_task_state", { taskId, taskState });
}

export function deleteTask(taskId: string): Promise<void> {
  return invoke<void>("delete_task", { taskId });
}

export function getTaskHistory(taskId: string): Promise<TaskRun[]> {
  return invoke<TaskRun[]>("get_task_history", { taskId });
}

export function runTaskNow(taskId: string): Promise<boolean> {
  return invoke<boolean>("run_task_now", { taskId });
}

/** Conversation tasks (ADR-0034), newest first. */
export function listTelegramMissions(): Promise<TelegramMission[]> {
  return invoke<TelegramMission[]>("list_telegram_missions");
}

export function stopTelegramMission(id: string): Promise<TelegramMission> {
  return invoke<TelegramMission>("stop_telegram_mission", { id });
}

export function resumeTelegramMission(id: string): Promise<TelegramMission> {
  return invoke<TelegramMission>("resume_telegram_mission", { id });
}

export function deleteTelegramMission(id: string): Promise<void> {
  return invoke<void>("delete_telegram_mission", { id });
}

export function onTelegramMission(handler: (mission: TelegramMission) => void): Promise<UnlistenFn> {
  return listen<TelegramMission>("telegram-mission", (event) => handler(event.payload));
}

/** AI drafts the note about a chat's person from its history; nothing is saved. */
export function draftTelegramChatAiNote(
  accountId: string,
  chatId: string,
  existing: string,
): Promise<string> {
  return invoke<string>("draft_telegram_chat_ai_note", { accountId, chatId, existing });
}

/** Check-in rounds (ADR-0037), newest first. */
export function listTelegramCheckInRounds(): Promise<CheckInRound[]> {
  return invoke<CheckInRound[]>("list_telegram_check_in_rounds");
}

export function closeTelegramCheckInRound(id: string): Promise<CheckInRound> {
  return invoke<CheckInRound>("close_telegram_check_in_round", { id });
}

export function remindTelegramCheckInNow(id: string): Promise<CheckInRound> {
  return invoke<CheckInRound>("remind_telegram_check_in_now", { id });
}

/** Deletes one check-in result; an open one stops without a report. */
export function deleteTelegramCheckInRound(id: string): Promise<void> {
  return invoke<void>("delete_telegram_check_in_round", { id });
}

/** Members of a group you administer, to choose check-in recipients. */
export function listGroupMembersForCheckIn(accountId: string, chatId: string): Promise<TelegramChatMember[]> {
  return invoke<TelegramChatMember[]>("list_group_members_for_check_in", { accountId, chatId });
}

export function onTelegramCheckIn(handler: (round: CheckInRound) => void): Promise<UnlistenFn> {
  return listen<CheckInRound>("telegram-check-in", (event) => handler(event.payload));
}

// ---- Task assistant (ADR-0038) ----

export type AssistantClient = {
  zone: { name: string; offset_minutes: number };
  language: string;
};
export type DraftKind = "check_in" | "conversation" | "notification";
export type DraftDelivery = "group" | "direct";
export type DraftRepeat = "once" | "daily" | "weekly" | "hourly";
export type AssistantSchedule = {
  repeat?: DraftRepeat | null;
  date?: string | null;
  time?: string | null;
  weekday?: number | null;
  every_hours?: number | null;
};
export type AssistantCandidate = {
  id: number;
  name: string;
  username: string | null;
  last_message_ms: number | null;
};
export type AssistantRef = { query: string } & (
  | { state: "pending" }
  | { state: "resolved"; id: number; name: string }
  | { state: "choose"; candidates: AssistantCandidate[] }
  | { state: "not_found" }
);
export type AssistantMissing = {
  draft: string;
  field: string;
  problem: string;
  allowed: string | null;
  choice: boolean;
};
export type AssistantDraft = {
  id: string;
  kind: DraftKind | null;
  name: string;
  schedule: AssistantSchedule;
  delivery: DraftDelivery | null;
  group: AssistantRef | null;
  people: AssistantRef[];
  goal: string;
  message: string;
  title: string;
  body: string;
  check_after_minutes: number | null;
  reminders: number | null;
  reminder_interval_minutes: number | null;
  close_after_hours: number | null;
  answer_rule: CheckInAnswerRule | null;
  max_messages: number | null;
  duration_hours: number | null;
  nudge_hours: number | null;
  source: string | null;
  /** Every group member except the owner, admins and bots. */
  everyone: boolean;
  everyone_loaded: boolean;
  missing: AssistantMissing[];
};
/** Field updates for one draft; only the given fields change. */
export type AssistantPatch = Partial<{
  draft: string;
  remove: boolean;
  kind: DraftKind;
  name: string;
  schedule: AssistantSchedule;
  delivery: DraftDelivery;
  group: string;
  people: string[];
  everyone: boolean;
  add_people: string[];
  remove_people: string[];
  goal: string;
  message: string;
  title: string;
  body: string;
  check_after_minutes: number;
  reminders: number;
  reminder_interval_minutes: number;
  close_after_hours: number;
  answer_rule: CheckInAnswerRule;
  max_messages: number;
  duration_hours: number;
  nudge_hours: number;
}>;
export type AssistantEntry = {
  id: number;
  role: "owner" | "assistant" | "notice";
  kind: "text" | "question" | "explain" | "error" | "report" | "created";
  text: string;
  suggestions: string[];
  at_ms: number;
};
export type AssistantReportTask = {
  draft: string;
  kind: DraftKind;
  name: string;
  delivery: DraftDelivery | null;
  group: string | null;
  recipients: string[];
  text: string;
  goal: string;
  schedule: AssistantSchedule;
  next_runs: string[];
  check_after_minutes: number | null;
  reminders: number | null;
  reminder_interval_minutes: number | null;
  close_after_hours: number | null;
  max_messages: number | null;
  duration_hours: number | null;
  nudge_hours: number | null;
  messages_per_day: number;
};
export type AssistantReport = {
  id: string;
  tasks: AssistantReportTask[];
  total_tasks: number;
  messages_per_day: number;
};
export type AssistantView = {
  entries: AssistantEntry[];
  drafts: AssistantDraft[];
  report: AssistantReport | null;
  ai_available: boolean;
  telegram_ready: boolean;
  busy: boolean;
  zone: { name: string; offset_minutes: number };
  /** A chat command waiting for Yes or No (ADR-0039). */
  confirm: AssistantConfirm | null;
  /** A confirmed language or theme change for the window to apply once. */
  client_action: AssistantClientAction | null;
  /** Chats picked with @ in this conversation (ADR-0039 amendment 1). */
  picks: AssistantPick[];
  /** A confirmed /send while it is held, being sent or failed. */
  outgoing: AssistantOutgoing | null;
};

export type AssistantOutgoing = {
  key: string;
  title: string;
  group: boolean;
  /** When the hold ends (ms since epoch). */
  due_ms: number;
  state: "held" | "sending" | "sent" | "failed" | "cancelled";
  reason: string | null;
};

/** One row of the assistant History tab (ADR-0039 point 7). */
export type AssistantHistoryRow = {
  id: string;
  /** RFC 3339 UTC. */
  at: string;
  command: string;
  risk: string;
  target: string;
  result: "done" | "failed" | "cancelled" | "expired" | string;
};

/** A chat offered in the @ list. */
export type AssistantPickOption = {
  id: number;
  name: string;
  username: string | null;
  last_message_ms: number | null;
  group: boolean;
};

export type AssistantPick = AssistantPickOption & { token: string };

export type AssistantConfirm = { id: string; command: string; risk: CommandRisk; text: string };

export type AssistantClientAction =
  | { kind: "language"; value: "uz" | "ru" | "en" }
  | { kind: "theme"; value: "dark" | "light" | "mint" };

export type CommandRisk = "read" | "reversible" | "people" | "destructive" | "secret" | "local";

/** One entry of the chat command registry (ADR-0039). */
export type AssistantCommand = {
  name: string;
  alias: string | null;
  description: string;
  risk: CommandRisk;
  needs_ai: boolean;
  readiness: "now" | "form" | "page";
};

export function assistantView(client: AssistantClient): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_view", { client });
}
export function assistantSend(client: AssistantClient, text: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_send", { client, text });
}
export function assistantEdit(client: AssistantClient, patch: AssistantPatch): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_edit", { client, patch });
}
export function assistantOptions(draft: string, slot: string): Promise<AssistantCandidate[]> {
  return invoke<AssistantCandidate[]>("assistant_options", { draft, slot });
}
export function assistantChoose(
  client: AssistantClient,
  draft: string,
  slot: string,
  candidate: number,
): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_choose", { client, draft, slot, candidate });
}
export function assistantDrop(client: AssistantClient, draft: string, slot: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_drop", { client, draft, slot });
}
export function assistantCancel(client: AssistantClient): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_cancel", { client });
}
export function assistantCreate(client: AssistantClient, report: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_create", { client, report });
}
export function assistantAttach(client: AssistantClient, text: string | null): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_attach", { client, text });
}
export function assistantConfirm(
  client: AssistantClient,
  id: string,
  accept: boolean,
): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_confirm", { client, id, accept });
}
export function assistantSendCancel(client: AssistantClient, key: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_send_cancel", { client, key });
}
export function assistantSendRetry(client: AssistantClient, key: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_send_retry", { client, key });
}
export function assistantHistory(): Promise<AssistantHistoryRow[]> {
  return invoke<AssistantHistoryRow[]>("assistant_history");
}
/** Rust changed the assistant on its own (a held message was sent). */
export function onAssistantChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("assistant-changed", () => handler());
}
export function assistantPeople(query: string): Promise<AssistantPickOption[]> {
  return invoke<AssistantPickOption[]>("assistant_people", { query });
}
export function assistantPick(client: AssistantClient, id: number): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_pick", { client, id });
}
export function assistantUnpick(client: AssistantClient, token: string): Promise<AssistantView> {
  return invoke<AssistantView>("assistant_unpick", { client, token });
}
/** The tray asks the window to show a page ("assistant"). */
export function onOpenPage(handler: (page: string) => void): Promise<UnlistenFn> {
  return listen<string>("open-page", (event) => handler(event.payload));
}
export function assistantCommands(language: string): Promise<AssistantCommand[]> {
  return invoke<AssistantCommand[]>("assistant_commands", { language });
}
/** Runtime settings changed from the assistant chat. */
export function onRuntimeSettings(handler: (settings: RuntimeSettings) => void): Promise<UnlistenFn> {
  return listen<RuntimeSettings>("runtime-settings", (event) => handler(event.payload));
}
/** The automation gate changed (tray menu, assistant chat). */
export function onRuntimeStatus(handler: (status: RuntimeStatus) => void): Promise<UnlistenFn> {
  return listen<RuntimeStatus>("runtime-status", (event) => handler(event.payload));
}
export function assistantSaveTemplate(language: string): Promise<boolean> {
  return invoke<boolean>("assistant_save_template", { language });
}
