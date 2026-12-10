import type { TelegramAuthState } from "./runtime";

export type AuthorizationMethod = "qr" | "phone";

export type AuthorizationMethodAction = "blocked" | "start_qr" | "start_phone";

export type AuthorizationView =
  | "gate_disabled"
  | "loading"
  | "qr"
  | "phone"
  | "code"
  | "password"
  | "confirmation"
  | "additional_verification"
  | "ready"
  | "cancelled"
  | "error"
  | "unsupported";

export function authorizationMethodAction(
  method: AuthorizationMethod,
  gateEnabled: boolean,
): AuthorizationMethodAction {
  if (!gateEnabled) return "blocked";
  return method === "qr" ? "start_qr" : "start_phone";
}

export function authorizationErrorMessage(error: unknown): string {
  const message =
    typeof error === "string"
      ? error
      : error instanceof Error
        ? error.message
        : "";
  if (!message.trim()) {
    return "Telegram authorization could not be updated. Check Developer Tools for runtime readiness.";
  }

  return message
    .replace(
      /(api[_ -]?hash|api[_ -]?id|password|authorization[_ -]?code|session[_ -]?key|token)\s*[:=]\s*[^\s,;]+/gi,
      "$1: [redacted]",
    )
    .slice(0, 500);
}

export function shouldRenderAuthorizationStatusMessage(
  view: AuthorizationView,
): boolean {
  return view !== "gate_disabled";
}

export function authorizationView(
  state: TelegramAuthState | null,
  method: AuthorizationMethod,
  gateEnabled: boolean,
  loading: boolean,
  cancelled: boolean,
  error: boolean,
): AuthorizationView {
  if (!gateEnabled) return "gate_disabled";
  if (loading) return "loading";
  if (error || state === "failed") return "error";
  if (state === "ready") return "ready";
  if (cancelled) return "cancelled";
  if (state === "closed" && method === "qr") return "qr";
  if (state === "closed" && method === "phone") return "phone";
  if (state === "wait_other_device_confirmation") return "confirmation";
  if (state === "wait_phone_number" && method === "phone") return "phone";
  if (state === "wait_phone_number" && method === "qr") return "qr";
  if (state === "wait_code") return "code";
  if (state === "wait_password") return "password";
  if (state === "wait_email_address" || state === "wait_email_code") {
    return "additional_verification";
  }
  if (state === "closed") return "cancelled";
  return "unsupported";
}

export function authorizationStateLabel(state: TelegramAuthState): string {
  return state.replaceAll("_", " ");
}

export function authorizationStateExplanation(
  state: TelegramAuthState,
): string {
  const explanations: Partial<Record<TelegramAuthState, string>> = {
    wait_other_device_confirmation:
      "Approve this sign-in from another logged-in device",
    wait_email_address: "Telegram requires an email address",
    wait_email_code: "Telegram requires an email verification code",
    wait_registration: "This account requires registration",
    wait_premium_purchase: "Telegram requires a Premium authorization step",
    wait_tdlib_parameters: "Preparing the secure Telegram session",
    wait_encryption_key: "Opening the protected local session",
    logging_out: "Signing out of this local session",
    closing: "Closing the protected local session",
    failed: "Telegram reported an authorization error",
  };
  return explanations[state] ?? "Waiting for Telegram authorization";
}
