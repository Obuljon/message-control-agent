import { useEffect, useState } from "react";
import { StatusCard } from "./components/StatusCard";
import { deleteMaxCredential, getRuntimeSettings, getRuntimeStatus, getTelegramStatus, saveMaxCredential, setAutostart, setRuntimeSettings, testMaxConnection, updateRuntimeStatus, type MaxAccountStatus, type TelegramStatus } from "./lib/runtime";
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
            The official TDLib transport is managed by the Rust runtime and verified without authentication. The authorization interface is ready for separately approved testing; phone numbers, codes, AI processing and live messages remain disabled here.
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
    </section>
  );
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
