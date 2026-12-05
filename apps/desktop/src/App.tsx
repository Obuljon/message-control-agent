import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { StatusCard } from "./components/StatusCard";
import { fallbackStatus, type RuntimeSettings, type RuntimeStatus } from "./lib/status";

function App() {
  const [status, setStatus] = useState<RuntimeStatus>(fallbackStatus);
  const [settings, setSettings] = useState<RuntimeSettings>({
    autostart_enabled: false,
    close_to_tray: true,
    notifications_enabled: true,
  });

  useEffect(() => {
    void invoke<RuntimeStatus>("get_runtime_status")
      .then(setStatus)
      .catch(() => {
        // Browser previews do not expose Tauri IPC; the safe fallback is intentional.
      });
    void invoke<RuntimeSettings>("get_runtime_settings").then(setSettings).catch(() => undefined);
  }, []);

  const updateSetting = (next: RuntimeSettings) => {
    setSettings(next);
    const command = next.autostart_enabled !== settings.autostart_enabled ? "set_autostart" : "set_runtime_settings";
    const args = command === "set_autostart" ? { enabled: next.autostart_enabled } : { settings: next };
    void invoke<RuntimeSettings>(command, args).then(setSettings).catch(() => setSettings(settings));
  };

  const updateStatus = (command: "pause_automation" | "resume_automation" | "emergency_stop" | "reset_emergency_stop") => {
    void invoke<RuntimeStatus>(command).then(setStatus).catch(() => undefined);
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

        <section className="mt-6 grid gap-6 md:grid-cols-2">
          <InfoCard
            eyebrow="Architecture"
            title="Rust owns the decisions"
            body="The Tauri shell presents status through a narrow IPC boundary. Future storage, scheduling, permissions, AI and adapters stay in Rust modules."
          />
          <InfoCard
            eyebrow="Safety posture"
            title="Fail closed by default"
            body="Phase 0 has no credentials, network clients, real accounts, automated sends or external AI calls. Mock behavior comes first."
          />
        </section>

        <footer className="mt-10 border-t border-slate-800 pt-5 text-sm text-slate-500">
          Phase 3 mock runtime · Windows · macOS · Linux · English / Uzbek / Russian planned
        </footer>
      </div>
    </main>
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
