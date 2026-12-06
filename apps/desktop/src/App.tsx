import { useEffect, useState } from "react";
import { StatusCard } from "./components/StatusCard";
import {
  deleteMaxCredential,
  createTask,
  deleteTask,
  getTaskHistory,
  getTasks,
  cancelAiRequest,
  cancelTelegramAuthorization,
  completeAiPrompt,
  disconnectSyntheticTelegram,
  getTelegramAuthorizationStatus,
  getAiProviderSettings,
  getRuntimeSettings,
  getRuntimeStatus,
  getSyntheticChats,
  getSyntheticMessages,
  getSyntheticTelegramAccounts,
  getTelegramStatus,
  saveMaxCredential,
  sendSyntheticMessage,
  logoutTelegramAccount,
  removeAiProviderKey,
  runTaskNow,
  saveAiProviderSettings,
  setAutostart,
  setTaskState,
  setRuntimeSettings,
  startTelegramAuthorization,
  startSyntheticTelegramAuthorization,
  submitTelegramCode,
  submitTelegramPassword,
  submitTelegramPhone,
  submitSyntheticTelegramCode,
  submitSyntheticTelegramPhone,
  testMaxConnection,
  testAiProviderConnection,
  updateTask,
  updateRuntimeStatus,
  type AiProviderSettings,
  type AiResponse,
  type ScheduledTask,
  type TaskAction,
  type TaskDraft,
  type TaskRun,
  type TaskSchedule,
  type MaxAccountStatus,
  type TelegramAuthState,
  type TelegramAuthorizationStatus,
  type SyntheticAuthorizationState,
  type SyntheticAuthorizationStatus,
  type SyntheticChat,
  type SyntheticMessage,
  type SyntheticTelegramAccount,
  type TelegramStatus,
} from "./lib/runtime";
import { fallbackStatus, type RuntimeSettings, type RuntimeStatus } from "./lib/status";

function App() {
  const [status, setStatus] = useState<RuntimeStatus>(fallbackStatus);
  const [settings, setSettings] = useState<RuntimeSettings>({
    autostart_enabled: false,
    close_to_tray: true,
    notifications_enabled: true,
  });
  const [telegramStatus, setTelegramStatus] = useState<TelegramStatus | null>(null);

  useEffect(() => {
    void getRuntimeStatus()
      .then(setStatus)
      .catch(() => {
        // Browser previews do not expose Tauri IPC; the safe fallback is intentional.
      });
    void getRuntimeSettings().then(setSettings).catch(() => undefined);
    void getTelegramStatus().then(setTelegramStatus).catch(() => undefined);
  }, []);

  const updateSetting = (next: RuntimeSettings) => {
    setSettings(next);
    const update = next.autostart_enabled !== settings.autostart_enabled ? setAutostart(next.autostart_enabled) : setRuntimeSettings(next);
    void update.then(setSettings).catch(() => setSettings(settings));
  };

  const updateStatus = (command: "pause_automation" | "resume_automation" | "emergency_stop" | "reset_emergency_stop") => {
    void updateRuntimeStatus(command).then(setStatus).catch(() => undefined);
  };

  return (
    <main className="min-h-screen px-6 py-10 text-slate-100 sm:px-10 lg:px-16">
      <div className="mx-auto max-w-5xl">
        <header className="mb-10 flex flex-col gap-5 sm:flex-row sm:items-end sm:justify-between">
          <div>
            <p className="text-sm font-semibold uppercase tracking-[0.35em] text-cyan-300">WALL-E</p>
            <h1 className="mt-3 text-4xl font-semibold tracking-tight text-white sm:text-5xl">
              Communication automation, built locally.
            </h1>
            <p className="mt-4 max-w-2xl text-base leading-7 text-slate-300">
              A transparent foundation for user-approved workflows across eligible messaging platforms.
            </p>
          </div>
          <div className="rounded-full border border-emerald-400/25 bg-emerald-400/10 px-4 py-2 text-sm text-emerald-200">
            No live integrations enabled
          </div>
        </header>

        <StatusCard status={status} />

        <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div>
              <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">Runtime controls</p>
              <h2 className="mt-2 text-xl font-semibold text-white">Always Active settings</h2>
              <p className="mt-2 text-sm text-slate-400">Rust owns lifecycle state; these controls are explicit and reversible.</p>
            </div>
            <div className="flex flex-wrap gap-3">
              <button className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950" onClick={() => updateStatus(status.automation_paused ? "resume_automation" : "pause_automation")}>
                {status.automation_paused ? "Resume" : "Pause"}
              </button>
              {status.emergency_stop ? (
                <button className="rounded-lg border border-amber-400/60 px-4 py-2 text-sm font-semibold text-amber-200" onClick={() => updateStatus("reset_emergency_stop")}>
                  Reset emergency stop
                </button>
              ) : (
                <button className="rounded-lg border border-rose-400/60 px-4 py-2 text-sm font-semibold text-rose-200" onClick={() => updateStatus("emergency_stop")}>
                  Emergency stop
                </button>
              )}
            </div>
          </div>
          <div className="mt-5 grid gap-3 sm:grid-cols-3">
            <Toggle label="Start with user session" checked={settings.autostart_enabled} onChange={(checked) => updateSetting({ ...settings, autostart_enabled: checked })} />
            <Toggle label="Close to tray" checked={settings.close_to_tray} onChange={(checked) => updateSetting({ ...settings, close_to_tray: checked })} />
            <Toggle label="Status notifications" checked={settings.notifications_enabled} onChange={(checked) => updateSetting({ ...settings, notifications_enabled: checked })} />
          </div>
        </section>

        <MaxAccountPanel />

        <TelegramPanel status={telegramStatus} />

        <SyntheticTelegramPanel />

        <TasksPanel />

        <AiProviderPanel />

        <section className="mt-6 grid gap-6 md:grid-cols-2">
          <InfoCard
            eyebrow="Architecture"
            title="Rust owns the decisions"
            body="The Tauri shell presents status through a narrow IPC boundary. Future storage, scheduling, permissions, AI and adapters stay in Rust modules."
          />
          <InfoCard
            eyebrow="Safety posture"
            title="Credentials stay in the OS vault"
            body="MAX support is bot-only and opt-in. Tokens are written through the native credential vault; this UI never stores or displays them."
          />
        </section>

        <footer className="mt-10 border-t border-slate-800 pt-5 text-sm text-slate-500">
          Phase 4 secure MAX foundation · Windows · macOS · Linux · English / Uzbek / Russian planned
        </footer>
      </div>
    </main>
  );
}

function MaxAccountPanel() {
  const [accountId, setAccountId] = useState("max-default");
  const [token, setToken] = useState("");
  const [status, setStatus] = useState<MaxAccountStatus | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  const saveAndTest = () => {
    if (!accountId.trim() || !token) {
      setMessage("Enter an account identifier and token. The token is never shown again.");
      return;
    }
    setBusy(true);
    setMessage("");
    void saveMaxCredential(accountId.trim(), token)
      .then(() => {
        setToken("");
        return testMaxConnection(accountId.trim());
      })
      .then(setStatus)
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "MAX connection could not be tested."))
      .finally(() => setBusy(false));
  };

  const remove = () => {
    setBusy(true);
    setMessage("");
    void deleteMaxCredential(accountId.trim())
      .then(setStatus)
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "MAX credential could not be removed."))
      .finally(() => setBusy(false));
  };

  return (
    <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">MAX Bot API</p>
          <h2 className="mt-2 text-xl font-semibold text-white">Secure account setup</h2>
          <p className="mt-2 max-w-2xl text-sm leading-6 text-slate-400">Only synthetic or user-authorized bot credentials belong here. Incoming production webhooks and personal accounts are not enabled.</p>
        </div>
        {status && <span className="rounded-full border border-slate-700 px-3 py-1 text-xs text-slate-300">{status.state.replaceAll("_", " ")}</span>}
      </div>
      <div className="mt-5 grid gap-3 sm:grid-cols-[1fr_1.5fr_auto]">
        <input aria-label="MAX account identifier" value={accountId} onChange={(event) => setAccountId(event.target.value)} placeholder="Account identifier" className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
        <input aria-label="MAX bot token" type="password" value={token} onChange={(event) => setToken(event.target.value)} placeholder="MAX bot token (not persisted in the UI)" autoComplete="off" className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
        <button disabled={busy} onClick={saveAndTest} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:cursor-not-allowed disabled:opacity-50">{busy ? "Working…" : "Save and test"}</button>
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-4">
        <button disabled={busy} onClick={remove} className="text-sm text-rose-300 disabled:opacity-50">Remove stored credential</button>
        {message && <p role="status" className="text-sm text-amber-200">{message}</p>}
      </div>
    </section>
  );
}

function TelegramPanel({ status }: { status: TelegramStatus | null }) {
  return (
    <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">Telegram · TDLib</p>
          <h2 className="mt-2 text-xl font-semibold text-white">User-account integration</h2>
          <p className="mt-2 max-w-2xl text-sm leading-6 text-slate-400">
            The official TDLib transport is managed by the Rust runtime and verified without authentication. The authorization interface is ready for separately approved testing; phone numbers, codes, AI processing and live messages remain disabled by default.
          </p>
        </div>
        <span className="rounded-full border border-amber-400/40 px-3 py-1 text-xs text-amber-200">
          {status?.state.replaceAll("_", " ") ?? "status unavailable"}
        </span>
      </div>
      <div className="mt-5 grid gap-3 sm:grid-cols-2">
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-sm text-slate-300">
          <p className="font-semibold text-white">Authentication</p>
          <p className="mt-2">{status?.authenticated ? "Authenticated account available." : "No account connected; live authentication is disabled."}</p>
          <p className="mt-2 text-slate-500">Account: {status?.account ?? "none configured"}</p>
          <p className="mt-2 text-slate-500">Native transport: {status?.native_transport.replaceAll("_", " ") ?? "unavailable"}</p>
          <p className="mt-2 text-slate-500">Native client: {status?.native_client.replaceAll("_", " ") ?? "not checked"}</p>
          <p className="mt-2 text-slate-500">TDLib version: {status?.tdlib_version ?? "not verified"}</p>
          <p className="mt-2 text-slate-500">Credential vault: {status?.credential_vault.replaceAll("_", " ") ?? "unavailable"}</p>
          <p className="mt-2 text-slate-500">Protected storage: {status?.protected_storage.replaceAll("_", " ") ?? "unavailable"}</p>
          <p className="mt-2 text-slate-500">Authorization: {status?.authorization.replaceAll("_", " ") ?? "disabled"}</p>
          <p className="mt-2 text-slate-500">Security readiness: {status?.security_ready ? "ready" : "blocked"}</p>
        </div>
        <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-sm text-slate-300">
          <p className="font-semibold text-white">Planned capabilities</p>
          <div className="mt-2 flex flex-wrap gap-2">
            {(status?.capabilities ?? ["user_authorization", "chat_discovery", "incoming_updates", "authorized_text"]).map((capability) => (
              <span key={capability} className="rounded-full border border-slate-700 px-2 py-1 text-xs text-slate-400">{capability.replaceAll("_", " ")}</span>
            ))}
          </div>
        </div>
      </div>
      <div className="mt-4 flex flex-wrap items-center gap-4">
        <button disabled className="rounded-lg border border-slate-700 px-4 py-2 text-sm font-semibold text-slate-500">Connect account</button>
        <button disabled className="text-sm text-slate-600">Disconnect</button>
        <button disabled className="text-sm text-slate-600">Remove credentials</button>
        <p role="status" className="text-sm text-amber-200">{status?.message ?? "Telegram status is available only inside the desktop shell."}</p>
      </div>
      <TelegramAuthorizationForm status={status} />
    </section>
  );
}

function TelegramAuthorizationForm({ status }: { status: TelegramStatus | null }) {
  const [accountId, setAccountId] = useState("telegram-primary");
  const [apiId, setApiId] = useState("");
  const [apiHash, setApiHash] = useState("");
  const [phoneNumber, setPhoneNumber] = useState("");
  const [code, setCode] = useState("");
  const [password, setPassword] = useState("");
  const [authorization, setAuthorization] = useState<TelegramAuthorizationStatus | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!status?.authorization_enabled || !accountId.trim()) return;
    void getTelegramAuthorizationStatus(accountId.trim()).then(setAuthorization).catch(() => undefined);
  }, [status?.authorization_enabled, accountId]);

  const run = (operation: () => Promise<TelegramAuthorizationStatus>) => {
    setBusy(true);
    setMessage("");
    void operation()
      .then((next) => {
        setAuthorization(next);
        setApiHash("");
        setCode("");
        setPassword("");
        setMessage(next.message);
      })
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "Telegram authorization could not be updated."))
      .finally(() => {
        setBusy(false);
        setApiHash("");
        setCode("");
        setPassword("");
      });
  };

  const state = authorization?.state ?? "closed";
  const account = accountId.trim();
  const parsedApiId = Number(apiId);
  const validApiId = Number.isInteger(parsedApiId) && parsedApiId > 0;

  return (
    <div className="mt-5 rounded-xl border border-slate-800 bg-slate-950/60 p-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <p className="font-semibold text-white">Authorization test interface</p>
          <p className="mt-1 text-xs leading-5 text-slate-400">This path is default-deny. It accepts only the current user’s own Telegram authorization data and never displays or persists secret values in the UI.</p>
        </div>
        <span className={`rounded-full border px-2 py-1 text-xs ${status?.authorization_enabled ? "border-amber-400/50 text-amber-200" : "border-slate-700 text-slate-500"}`}>
          {status?.authorization_enabled ? "owner-approved gate enabled" : "approval gate disabled"}
        </span>
      </div>
      {!status?.authorization_enabled ? (
        <p role="status" className="mt-3 text-sm text-amber-200">Live authorization remains disabled. Enable the separately approved debug test gate with <code>WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1</code>; no account data is accepted while it is disabled.</p>
      ) : (
        <>
          <div className="mt-4 grid gap-3 md:grid-cols-3">
            <input aria-label="Telegram account identifier" value={accountId} onChange={(event) => setAccountId(event.target.value)} placeholder="Account identifier" className="rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
            <input aria-label="Telegram API ID" inputMode="numeric" value={apiId} onChange={(event) => setApiId(event.target.value)} placeholder="API ID" className="rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
            <input aria-label="Telegram API hash" type="password" autoComplete="off" value={apiHash} onChange={(event) => setApiHash(event.target.value)} placeholder="API hash (blank uses vault)" className="rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
          </div>
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <button disabled={busy || !account || !validApiId} onClick={() => run(() => startTelegramAuthorization(account, parsedApiId, apiHash))} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">{busy ? "Working…" : "Start or resume"}</button>
            <span className="text-xs text-slate-500">State: {authorizationStateLabel(state)}</span>
          </div>
          {state === "wait_phone_number" && (
            <div className="mt-3 flex flex-wrap gap-3">
              <input aria-label="Telegram phone number" value={phoneNumber} onChange={(event) => setPhoneNumber(event.target.value)} placeholder="Phone number in international format" className="min-w-64 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
              <button disabled={busy || !phoneNumber} onClick={() => run(() => submitTelegramPhone(account, phoneNumber))} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Submit phone</button>
            </div>
          )}
          {state === "wait_code" && (
            <div className="mt-3 flex flex-wrap gap-3">
              <input aria-label="Telegram authorization code" inputMode="numeric" value={code} onChange={(event) => setCode(event.target.value)} placeholder="Authorization code" className="min-w-64 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
              <button disabled={busy || !code} onClick={() => run(() => submitTelegramCode(account, code))} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Submit code</button>
            </div>
          )}
          {state === "wait_password" && (
            <div className="mt-3 flex flex-wrap gap-3">
              <input aria-label="Telegram two-step verification password" type="password" autoComplete="off" value={password} onChange={(event) => setPassword(event.target.value)} placeholder="Two-step verification password" className="min-w-64 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
              <button disabled={busy || !password} onClick={() => run(() => submitTelegramPassword(account, password))} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Submit password</button>
            </div>
          )}
          <div className="mt-3 flex flex-wrap items-center gap-4">
            {state !== "closed" && state !== "ready" && <button disabled={busy} onClick={() => run(() => cancelTelegramAuthorization(account))} className="text-sm text-amber-200 disabled:opacity-50">Cancel and preserve session</button>}
            {state === "ready" && <button disabled={busy} onClick={() => run(() => logoutTelegramAccount(account))} className="text-sm text-rose-300 disabled:opacity-50">Log out and remove local TDLib session</button>}
            <p role="status" className="text-sm text-amber-200">{message || authorization?.message}</p>
          </div>
        </>
      )}
    </div>
  );
}

function authorizationStateLabel(state: TelegramAuthState) {
  return state.replaceAll("_", " ");
}

function SyntheticTelegramPanel() {
  const [accounts, setAccounts] = useState<SyntheticTelegramAccount[]>([]);
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [chats, setChats] = useState<SyntheticChat[]>([]);
  const [selectedChatId, setSelectedChatId] = useState("");
  const [messages, setMessages] = useState<SyntheticMessage[]>([]);
  const [phone, setPhone] = useState("");
  const [code, setCode] = useState("");
  const [draft, setDraft] = useState("");
  const [message, setMessage] = useState("Loading synthetic workspace…");
  const [busy, setBusy] = useState(false);

  const selectedAccount = accounts.find((account) => account.id === selectedAccountId);
  const selectedAuthorization = selectedAccount?.authorization;
  const visibleChats = selectedAuthorization === "ready" ? chats : [];
  const selectedChat = visibleChats.find((chat) => chat.id === selectedChatId);
  const visibleMessages = selectedAuthorization === "ready" && selectedChat ? messages : [];

  const selectAccount = (accountId: string) => {
    setSelectedAccountId(accountId);
    setChats([]);
    setSelectedChatId("");
    setMessages([]);
  };

  const refreshAccounts = () => {
    void getSyntheticTelegramAccounts()
      .then((nextAccounts) => {
        setAccounts(nextAccounts);
        setSelectedAccountId((current) => current || nextAccounts[0]?.id || "");
        setMessage("Synthetic data only. No Telegram account or personal messages are accessed.");
      })
      .catch(() => setMessage("Synthetic workspace is available only inside the desktop shell."));
  };

  useEffect(refreshAccounts, []);

  useEffect(() => {
    if (!selectedAccountId || selectedAuthorization !== "ready") {
      return;
    }
    void getSyntheticChats(selectedAccountId)
      .then((nextChats) => {
        setChats(nextChats);
        setSelectedChatId((current) => nextChats.some((chat) => chat.id === current) ? current : nextChats[0]?.id || "");
      })
      .catch((error: unknown) => setMessage(error instanceof Error ? error.message : "Synthetic chats could not be loaded."));
  }, [selectedAccountId, selectedAuthorization]);

  useEffect(() => {
    if (!selectedAccountId || !selectedChatId || selectedAuthorization !== "ready") {
      return;
    }
    void getSyntheticMessages(selectedAccountId, selectedChatId)
      .then(setMessages)
      .catch((error: unknown) => setMessage(error instanceof Error ? error.message : "Synthetic messages could not be loaded."));
  }, [selectedAccountId, selectedChatId, selectedAuthorization]);

  const applyAuthorization = (operation: () => Promise<SyntheticAuthorizationStatus>) => {
    setBusy(true);
    setMessage("");
    void operation()
      .then((next) => {
        if (next.authorization !== "ready") {
          setChats([]);
          setSelectedChatId("");
          setMessages([]);
        }
        refreshAccounts();
      })
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "Synthetic authorization could not be updated."))
      .finally(() => setBusy(false));
  };

  const sendMessage = () => {
    if (!selectedAccountId || !selectedChatId || !draft.trim()) return;
    setBusy(true);
    void sendSyntheticMessage(selectedAccountId, selectedChatId, draft)
      .then((sent) => {
        setMessages((current) => [...current, sent]);
        setDraft("");
      })
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "Synthetic message could not be sent."))
      .finally(() => setBusy(false));
  };

  return (
    <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">Synthetic Telegram workspace</p>
          <h2 className="mt-2 text-xl font-semibold text-white">Accounts and local chat demo</h2>
          <p className="mt-2 max-w-3xl text-sm leading-6 text-slate-400">
            Exercise the account and chat experience with deterministic in-memory fixtures. This panel never calls TDLib, a network, or a live Telegram account.
          </p>
        </div>
        <span className="rounded-full border border-emerald-400/40 px-3 py-1 text-xs text-emerald-200">synthetic only</span>
      </div>

      <div className="mt-5 grid gap-5 lg:grid-cols-[minmax(13rem,0.8fr)_minmax(0,1.8fr)]">
        <div className="space-y-3">
          <p className="text-sm font-semibold text-white">Accounts</p>
          {accounts.map((account) => (
            <button
              key={account.id}
              className={`w-full rounded-xl border p-4 text-left transition ${account.id === selectedAccountId ? "border-cyan-300/70 bg-cyan-300/10" : "border-slate-800 bg-slate-950/60 hover:border-slate-600"}`}
              onClick={() => selectAccount(account.id)}
            >
              <span className="block font-semibold text-white">{account.label}</span>
              <span className="mt-1 block text-xs text-slate-400">{authorizationLabel(account.authorization)}</span>
            </button>
          ))}
          {selectedAccount && selectedAccount.authorization !== "ready" && (
            <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4">
              <p className="text-sm font-semibold text-white">Synthetic authorization</p>
              <p className="mt-2 text-xs leading-5 text-slate-400">Demo values: phone <code className="text-cyan-200">+15550001111</code>, code <code className="text-cyan-200">12345</code>.</p>
              {selectedAccount.authorization === "not_configured" || selectedAccount.authorization === "disconnected" ? (
                <button disabled={busy} onClick={() => applyAuthorization(() => startSyntheticTelegramAuthorization(selectedAccount.id))} className="mt-3 w-full rounded-lg bg-cyan-400 px-3 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Start demo flow</button>
              ) : selectedAccount.authorization === "waiting_phone_number" ? (
                <div className="mt-3 space-y-2">
                  <input aria-label="Synthetic phone number" value={phone} onChange={(event) => setPhone(event.target.value)} placeholder="Synthetic phone number" className="w-full rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
                  <button disabled={busy} onClick={() => applyAuthorization(() => submitSyntheticTelegramPhone(selectedAccount.id, phone))} className="w-full rounded-lg bg-cyan-400 px-3 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Submit phone</button>
                </div>
              ) : (
                <div className="mt-3 space-y-2">
                  <input aria-label="Synthetic authorization code" value={code} onChange={(event) => setCode(event.target.value)} placeholder="Synthetic authorization code" className="w-full rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
                  <button disabled={busy} onClick={() => applyAuthorization(() => submitSyntheticTelegramCode(selectedAccount.id, code))} className="w-full rounded-lg bg-cyan-400 px-3 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Submit code</button>
                </div>
              )}
            </div>
          )}
          {selectedAccount?.authorization === "ready" && (
            <button disabled={busy} onClick={() => applyAuthorization(() => disconnectSyntheticTelegram(selectedAccount.id))} className="w-full rounded-lg border border-rose-400/60 px-3 py-2 text-sm font-semibold text-rose-200 disabled:opacity-50">Disconnect demo account</button>
          )}
        </div>

        <div className="grid gap-4 md:grid-cols-[minmax(11rem,0.7fr)_minmax(0,1.3fr)]">
          <div>
            <p className="text-sm font-semibold text-white">Chats</p>
            <div className="mt-3 space-y-2">
              {visibleChats.length === 0 ? <p className="text-sm text-slate-500">Authorize the demo account to view synthetic chats.</p> : visibleChats.map((chat) => (
                <button key={chat.id} onClick={() => setSelectedChatId(chat.id)} className={`w-full rounded-xl border p-3 text-left ${chat.id === selectedChatId ? "border-cyan-300/70 bg-cyan-300/10" : "border-slate-800 bg-slate-950/60"}`}>
                  <span className="block text-sm font-semibold text-white">{chat.title}</span>
                  <span className="mt-1 block text-xs text-slate-400">{chat.preview}</span>
                </button>
              ))}
            </div>
          </div>
          <div className="flex min-h-64 flex-col rounded-xl border border-slate-800 bg-slate-950/60 p-4">
            <p className="text-sm font-semibold text-white">{selectedChat?.title ?? "Select a synthetic chat"}</p>
            <div className="mt-3 flex-1 space-y-2 overflow-y-auto">
              {visibleMessages.map((item) => (
                <div key={item.id} className={`max-w-[90%] rounded-lg px-3 py-2 text-sm ${item.direction === "outbound" ? "ml-auto bg-cyan-400/15 text-cyan-100" : "bg-slate-800 text-slate-200"}`}>
                  <p className="text-xs text-slate-500">{item.sender}</p>
                  <p className="mt-1">{item.body}</p>
                </div>
              ))}
              {selectedChat && visibleMessages.length === 0 && <p className="text-sm text-slate-500">No synthetic messages yet.</p>}
            </div>
            <div className="mt-4 flex gap-2">
              <input aria-label="Synthetic message" disabled={!selectedChat || selectedAccount?.authorization !== "ready" || busy} value={draft} onChange={(event) => setDraft(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter") sendMessage(); }} placeholder="Write a synthetic message" className="min-w-0 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300 disabled:opacity-50" />
              <button disabled={!selectedChat || selectedAccount?.authorization !== "ready" || busy || !draft.trim()} onClick={sendMessage} className="rounded-lg bg-cyan-400 px-3 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">Send</button>
            </div>
          </div>
        </div>
      </div>
      <p role="status" className="mt-4 text-sm text-amber-200">{message}</p>
    </section>
  );
}

function TasksPanel() {
  const [tasks, setTasks] = useState<ScheduledTask[]>([]);
  const [editing, setEditing] = useState<ScheduledTask | null>(null);
  const [name, setName] = useState("Synthetic reminder");
  const [scheduleType, setScheduleType] = useState<TaskSchedule["type"]>("one_time");
  const [firstDue, setFirstDue] = useState(defaultTaskDateTime());
  const [intervalSeconds, setIntervalSeconds] = useState("3600");
  const [weekday, setWeekday] = useState("1");
  const [localTime, setLocalTime] = useState("09:00");
  const [actionType, setActionType] = useState<TaskAction["type"]>("notification");
  const [title, setTitle] = useState("WALL-E task");
  const [body, setBody] = useState("A scheduled synthetic reminder.");
  const [prompt, setPrompt] = useState("Summarize this scheduled synthetic note.");
  const [accountId, setAccountId] = useState("synthetic-demo");
  const [chatId, setChatId] = useState("synthetic-demo-chat-1");
  const [timezone, setTimezone] = useState(() => Intl.DateTimeFormat().resolvedOptions().timeZone || "Asia/Tashkent");
  const [enabled, setEnabled] = useState(true);
  const [message, setMessage] = useState("Loading tasks…");
  const [history, setHistory] = useState<Record<string, TaskRun[]>>({});
  const [busy, setBusy] = useState(false);

  const refresh = () => {
    void getTasks().then((next) => {
      setTasks(next);
      setMessage("Tasks are stored in protected local SQLite storage.");
    }).catch(() => setMessage("Task storage is not ready yet; keep the desktop runtime running."));
  };

  useEffect(refresh, []);

  const clearForm = () => {
    setEditing(null);
    setName("Synthetic reminder");
    setScheduleType("one_time");
    setFirstDue(defaultTaskDateTime());
    setIntervalSeconds("3600");
    setWeekday("1");
    setLocalTime("09:00");
    setActionType("notification");
    setTitle("WALL-E task");
    setBody("A scheduled synthetic reminder.");
    setPrompt("Summarize this scheduled synthetic note.");
    setEnabled(true);
  };

  const loadTask = (task: ScheduledTask) => {
    setEditing(task);
    setName(task.name);
    setTimezone(task.timezone);
    setEnabled(task.state === "enabled");
    setScheduleType(task.schedule.type);
    if (task.schedule.type === "one_time") setFirstDue(task.schedule.at.slice(0, 16));
    if (task.schedule.type === "interval") setIntervalSeconds(String(task.schedule.seconds));
    if (task.schedule.type === "weekly") setWeekday(String(task.schedule.weekday));
    if (task.schedule.type === "daily" || task.schedule.type === "weekly") setLocalTime(`${String(task.schedule.hour).padStart(2, "0")}:${String(task.schedule.minute).padStart(2, "0")}`);
    setFirstDue(task.next_due_at?.slice(0, 16) || defaultTaskDateTime());
    setActionType(task.action.type);
    if (task.action.type === "notification") { setTitle(task.action.title); setBody(task.action.body); }
    if (task.action.type === "ai_prompt") setPrompt(task.action.prompt);
    if (task.action.type === "synthetic_messenger") { setAccountId(task.action.account_id); setChatId(task.action.chat_id); setBody(task.action.body); }
  };

  const makeSchedule = (): TaskSchedule => {
    if (scheduleType === "one_time") return { type: "one_time", at: new Date(firstDue).toISOString() };
    if (scheduleType === "interval") return { type: "interval", seconds: Math.max(1, Number(intervalSeconds) || 1) };
    const [hour, minute] = localTime.split(":").map(Number);
    if (scheduleType === "daily") return { type: "daily", hour, minute };
    return { type: "weekly", weekday: Number(weekday), hour, minute };
  };

  const makeAction = (): TaskAction => {
    if (actionType === "notification") return { type: "notification", title, body };
    if (actionType === "ai_prompt") return { type: "ai_prompt", prompt };
    return { type: "synthetic_messenger", account_id: accountId, chat_id: chatId, body };
  };

  const save = () => {
    const schedule = makeSchedule();
    const draft: TaskDraft = { name, schedule, action: makeAction(), timezone, next_due_at: new Date(firstDue).toISOString(), enabled };
    setBusy(true);
    const request = editing ? updateTask({ ...editing, ...draft, state: enabled ? "enabled" : "disabled", next_due_at: draft.next_due_at }) : createTask(draft);
    void request.then(() => { setMessage(editing ? "Task updated." : "Task created."); clearForm(); refresh(); }).catch((error: unknown) => setMessage(typeof error === "string" ? error : "Task could not be saved.")).finally(() => setBusy(false));
  };

  const toggle = (task: ScheduledTask) => {
    void setTaskState(task.id, task.state === "enabled" ? "disabled" : "enabled").then(() => refresh()).catch(() => setMessage("Task state could not be changed."));
  };

  const run = (task: ScheduledTask) => {
    setMessage(`Running ${task.name} now…`);
    void runTaskNow(task.id).then((ran) => setMessage(ran ? "Task run completed; see execution history." : "Task was not available for execution.")).then(refresh).catch((error: unknown) => setMessage(typeof error === "string" ? error : "Task could not run."));
  };

  const showHistory = (task: ScheduledTask) => {
    void getTaskHistory(task.id).then((runs) => setHistory({ ...history, [task.id]: runs })).catch(() => setMessage("Task history could not be loaded."));
  };

  return (
    <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">Task scheduler</p>
          <h2 className="mt-2 text-xl font-semibold text-white">Local automation tasks</h2>
          <p className="mt-2 max-w-3xl text-sm leading-6 text-slate-400">Tasks persist in the protected database and run inside the existing background runtime. Missed recurring occurrences are skipped safely; unfinished runs are marked interrupted after restart.</p>
        </div>
        <button onClick={clearForm} className="rounded-lg border border-cyan-300/60 px-4 py-2 text-sm font-semibold text-cyan-100">New task</button>
      </div>

      <div className="mt-5 grid gap-3 md:grid-cols-2">
        <input aria-label="Task name" value={name} onChange={(event) => setName(event.target.value)} placeholder="Task name" className={taskInputClass} />
        <input aria-label="Task timezone" value={timezone} onChange={(event) => setTimezone(event.target.value)} placeholder="Asia/Tashkent" className={taskInputClass} />
        <select aria-label="Schedule type" value={scheduleType} onChange={(event) => setScheduleType(event.target.value as TaskSchedule["type"])} className={taskInputClass}>
          <option value="one_time">One-time</option><option value="interval">Recurring interval</option><option value="daily">Daily</option><option value="weekly">Weekly</option>
        </select>
        {scheduleType === "interval" ? <input aria-label="Interval seconds" type="number" min="1" value={intervalSeconds} onChange={(event) => setIntervalSeconds(event.target.value)} className={taskInputClass} /> : <input aria-label="First execution" type="datetime-local" value={firstDue} onChange={(event) => setFirstDue(event.target.value)} className={taskInputClass} />}
        {(scheduleType === "daily" || scheduleType === "weekly") && <input aria-label="Local execution time" type="time" value={localTime} onChange={(event) => setLocalTime(event.target.value)} className={taskInputClass} />}
        {scheduleType === "weekly" && <select aria-label="Weekday" value={weekday} onChange={(event) => setWeekday(event.target.value)} className={taskInputClass}><option value="1">Monday</option><option value="2">Tuesday</option><option value="3">Wednesday</option><option value="4">Thursday</option><option value="5">Friday</option><option value="6">Saturday</option><option value="7">Sunday</option></select>}
        <select aria-label="Task action" value={actionType} onChange={(event) => setActionType(event.target.value as TaskAction["type"])} className={taskInputClass}><option value="notification">Desktop notification</option><option value="ai_prompt">Standalone AI prompt</option><option value="synthetic_messenger">Synthetic messenger action</option></select>
        {actionType === "ai_prompt" ? <textarea aria-label="Task AI prompt" value={prompt} onChange={(event) => setPrompt(event.target.value)} rows={2} className={taskInputClass} /> : <textarea aria-label="Task body" value={body} onChange={(event) => setBody(event.target.value)} rows={2} className={taskInputClass} />}
        {actionType === "notification" && <input aria-label="Notification title" value={title} onChange={(event) => setTitle(event.target.value)} placeholder="Notification title" className={taskInputClass} />}
        {actionType === "synthetic_messenger" && <><input aria-label="Synthetic account" value={accountId} onChange={(event) => setAccountId(event.target.value)} placeholder="Synthetic account" className={taskInputClass} /><input aria-label="Synthetic chat" value={chatId} onChange={(event) => setChatId(event.target.value)} placeholder="Synthetic chat" className={taskInputClass} /></>}
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-3"><label className="flex items-center gap-2 text-sm text-slate-200"><input type="checkbox" checked={enabled} onChange={(event) => setEnabled(event.target.checked)} /> Enabled</label><button disabled={busy || !name.trim()} onClick={save} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">{busy ? "Saving…" : editing ? "Save changes" : "Create task"}</button>{editing && <button onClick={clearForm} className="rounded-lg border border-slate-700 px-4 py-2 text-sm text-slate-300">Cancel edit</button>}</div>

      <div className="mt-5 space-y-3">
        {tasks.length === 0 && <p className="rounded-lg border border-slate-800 bg-slate-950/60 p-4 text-sm text-slate-500">No tasks yet.</p>}
        {tasks.map((task) => <div key={task.id} className="rounded-xl border border-slate-800 bg-slate-950/60 p-4"><div className="flex flex-wrap items-start justify-between gap-3"><div><p className="font-semibold text-white">{task.name}</p><p className="mt-1 text-xs text-slate-500">{task.state} · next {task.next_due_at ? formatTaskTime(task.next_due_at) : "not scheduled"} · {task.action.type.replaceAll("_", " ")}</p></div><div className="flex flex-wrap gap-2">{task.state !== "cancelled" && <button onClick={() => toggle(task)} className="text-xs text-cyan-200">{task.state === "enabled" ? "Disable" : "Enable"}</button>}<button onClick={() => run(task)} disabled={task.state !== "enabled"} className="text-xs text-emerald-200 disabled:opacity-40">Run now</button><button onClick={() => showHistory(task)} className="text-xs text-slate-300">History</button><button onClick={() => loadTask(task)} disabled={task.state === "cancelled"} className="text-xs text-amber-200 disabled:opacity-40">Edit</button>{task.state !== "cancelled" && <button onClick={() => void setTaskState(task.id, "cancelled").then(refresh)} className="text-xs text-amber-300">Cancel</button>}<button onClick={() => { if (window.confirm("Delete this task?")) void deleteTask(task.id).then(refresh); }} className="text-xs text-rose-300">Delete</button></div></div>{history[task.id] && <div className="mt-3 space-y-1 border-t border-slate-800 pt-3 text-xs text-slate-400">{history[task.id].length === 0 ? <p>No executions yet.</p> : history[task.id].map((run) => <p key={run.id}>{formatTaskTime(run.scheduled_at)} · {run.state}{run.error ? ` · ${run.error}` : ""}</p>)}</div>}</div>)}
      </div>
      <p role="status" className="mt-3 text-sm text-amber-200">{message}</p>
    </section>
  );
}

const taskInputClass = "rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300";

function defaultTaskDateTime() {
  return new Date(Date.now() + 60_000).toISOString().slice(0, 16);
}

function formatTaskTime(value: string) {
  return new Date(value).toLocaleString();
}

function AiProviderPanel() {
  const [settings, setSettings] = useState<AiProviderSettings>({ provider: "mock", endpoint: "", model: "synthetic-demo", enabled: false, api_key_configured: false });
  const [apiKey, setApiKey] = useState("");
  const [prompt, setPrompt] = useState("Summarize this synthetic note in one sentence.");
  const [response, setResponse] = useState<AiResponse | null>(null);
  const [message, setMessage] = useState("Loading provider settings…");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void getAiProviderSettings().then((next) => {
      setSettings(next);
      setMessage("Provider settings are local and disabled until explicitly authorized.");
    }).catch(() => setMessage("AI settings are available only inside the desktop shell."));
  }, []);

  const save = () => {
    setBusy(true);
    void saveAiProviderSettings({ ...settings, api_key_configured: false }, apiKey)
      .then((next) => {
        setSettings(next);
        setApiKey("");
        setMessage("Saved locally. No Telegram or other messenger data is sent to the provider.");
      })
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "Provider settings could not be saved."))
      .finally(() => setBusy(false));
  };

  const testConnection = () => {
    setBusy(true);
    setMessage("Testing the explicitly configured provider…");
    void testAiProviderConnection()
      .then((next) => setMessage(next.message))
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "Provider connection could not be tested."))
      .finally(() => setBusy(false));
  };

  const generate = () => {
    setBusy(true);
    setResponse(null);
    setMessage("Generating from standalone playground text…");
    void completeAiPrompt(prompt)
      .then((next) => {
        setResponse(next);
        setMessage("Completed. This request was independent of Telegram and messenger data.");
      })
      .catch((error: unknown) => setMessage(typeof error === "string" ? error : "AI request could not be completed."))
      .finally(() => setBusy(false));
  };

  const cancel = () => {
    void cancelAiRequest().then((next) => setMessage(next.message)).catch(() => setMessage("AI request cancellation could not be requested."));
  };

  const externalProvider = settings.provider !== "mock";
  const endpointPlaceholder = settings.provider === "ollama" ? "Optional: http://127.0.0.1:11434" : "https://provider.example/v1";

  return (
    <section className="mt-6 rounded-2xl border border-slate-800 bg-slate-900/70 p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">AI provider settings</p>
          <h2 className="mt-2 text-xl font-semibold text-white">Standalone AI playground</h2>
          <p className="mt-2 max-w-3xl text-sm leading-6 text-slate-400">Use synthetic or user-entered text only. Provider use is disabled until you explicitly enable and save it; Telegram and other messenger data never enter this playground.</p>
        </div>
        <span className={`rounded-full border px-3 py-1 text-xs ${settings.enabled ? "border-emerald-400/40 text-emerald-200" : "border-amber-400/40 text-amber-200"}`}>{settings.enabled ? "explicitly enabled" : "disabled by default"}</span>
      </div>
      <div className="mt-5 grid gap-3 md:grid-cols-[1fr_1.2fr_1fr]">
        <select aria-label="AI provider" value={settings.provider} onChange={(event) => setSettings({ ...settings, provider: event.target.value as AiProviderSettings["provider"] })} className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300">
          <option value="mock">Mock provider</option>
          <option value="ollama">Local Ollama</option>
          <option value="open_ai_compatible">OpenAI-compatible endpoint</option>
        </select>
        <input aria-label="AI provider endpoint" value={settings.endpoint} onChange={(event) => setSettings({ ...settings, endpoint: event.target.value })} placeholder={settings.provider === "mock" ? "Not used by mock provider" : endpointPlaceholder} className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
        <input aria-label="AI provider model" value={settings.model} onChange={(event) => setSettings({ ...settings, model: event.target.value })} placeholder="Model name" className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
      </div>
      <div className="mt-3 grid gap-3 md:grid-cols-[1fr_auto_auto_auto]">
        <input aria-label="AI provider API key" type="password" autoComplete="off" value={apiKey} onChange={(event) => setApiKey(event.target.value)} placeholder={externalProvider ? (settings.api_key_configured ? "API key stored in OS vault (blank keeps it)" : "API key (stored only in OS vault)") : "No key required for mock provider"} disabled={!externalProvider} className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300 disabled:opacity-50" />
        <label className="flex items-center gap-2 rounded-lg border border-slate-700 px-3 py-2 text-sm text-slate-200"><input type="checkbox" checked={settings.enabled} onChange={(event) => setSettings({ ...settings, enabled: event.target.checked })} /> Allow provider use</label>
        <button disabled={busy} onClick={save} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">{busy ? "Saving…" : "Save"}</button>
        <button disabled={busy || !settings.enabled} onClick={testConnection} className="rounded-lg border border-cyan-300/60 px-4 py-2 text-sm font-semibold text-cyan-100 disabled:opacity-50">Test connection</button>
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-4 text-xs text-slate-500">
        <span>Credential: {settings.api_key_configured ? "stored in OS vault" : "not configured"}</span>
        {externalProvider && <button disabled={busy || !settings.api_key_configured} onClick={() => { setBusy(true); void removeAiProviderKey().then(setSettings).then(() => setMessage("Provider API key removed from the OS vault.")).catch(() => setMessage("Provider API key could not be removed.")).finally(() => setBusy(false)); }} className="text-rose-300 disabled:opacity-50">Remove stored key</button>}
      </div>
      <div className="mt-5 rounded-xl border border-slate-800 bg-slate-950/60 p-4">
        <p className="font-semibold text-white">Playground input</p>
        <textarea aria-label="AI playground prompt" value={prompt} onChange={(event) => setPrompt(event.target.value)} rows={4} className="mt-3 w-full rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white outline-none focus:border-cyan-300" />
        <div className="mt-3 flex flex-wrap gap-3">
          <button disabled={busy || !settings.enabled || !prompt.trim()} onClick={generate} className="rounded-lg bg-cyan-400 px-4 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">{busy ? "Working…" : "Generate response"}</button>
          <button disabled={!busy} onClick={cancel} className="rounded-lg border border-amber-400/60 px-4 py-2 text-sm font-semibold text-amber-200 disabled:opacity-50">Cancel request</button>
        </div>
        {response && <div className="mt-4 rounded-lg border border-slate-800 bg-slate-900 p-3 text-sm text-slate-200"><p className="text-xs text-slate-500">{response.provider} · {response.model}</p><p className="mt-2 whitespace-pre-wrap">{response.text}</p></div>}
      </div>
      <p role="status" className="mt-3 text-sm text-amber-200">{message}</p>
    </section>
  );
}

function authorizationLabel(state: SyntheticAuthorizationState) {
  return state.replaceAll("_", " ");
}

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="flex cursor-pointer items-center justify-between gap-3 rounded-xl border border-slate-800 bg-slate-950/60 p-4 text-sm text-slate-200">
      <span>{label}</span>
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} className="h-4 w-4 accent-cyan-300" />
    </label>
  );
}

function InfoCard({ eyebrow, title, body }: { eyebrow: string; title: string; body: string }) {
  return (
    <article className="rounded-2xl border border-slate-800 bg-slate-900/50 p-6">
      <p className="text-xs font-semibold uppercase tracking-[0.24em] text-slate-500">{eyebrow}</p>
      <h2 className="mt-3 text-xl font-semibold text-white">{title}</h2>
      <p className="mt-3 text-sm leading-6 text-slate-300">{body}</p>
    </article>
  );
}

export default App;
