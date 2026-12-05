import type { RuntimeStatus } from "../lib/status";
import { modeLabel } from "../lib/status";

type StatusCardProps = {
  status: RuntimeStatus;
};

export function StatusCard({ status }: StatusCardProps) {
  return (
    <section className="rounded-2xl border border-cyan-900/60 bg-slate-900/80 p-6 shadow-2xl shadow-cyan-950/30">
      <div className="flex items-start justify-between gap-4">
        <div>
          <p className="text-xs font-semibold uppercase tracking-[0.24em] text-cyan-300">Runtime status</p>
          <h2 className="mt-2 text-2xl font-semibold text-white">{status.phase}</h2>
        </div>
        <span className="rounded-full border border-amber-400/30 bg-amber-400/10 px-3 py-1 text-xs font-semibold text-amber-200">
          {modeLabel(status.mode)}
        </span>
      </div>
      <p className="mt-4 max-w-2xl text-sm leading-6 text-slate-300">{status.message}</p>
      <p className="mt-2 text-xs uppercase tracking-wider text-slate-500">
        State: {status.runtime_state.replaceAll("_", " ")} · {status.background_active ? "background active" : "background stopped"}
        {status.emergency_stop ? " · emergency stop" : ""}
      </p>
      <div className="mt-6 grid gap-3 sm:grid-cols-3">
        <Metric label="Automation" value={status.automation_paused ? "Paused" : "Ready"} />
        <Metric label="Accounts" value={String(status.active_accounts)} />
        <Metric label="Tasks" value={String(status.active_tasks)} />
      </div>
    </section>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-xl border border-slate-800 bg-slate-950/60 p-4">
      <p className="text-xs uppercase tracking-wider text-slate-500">{label}</p>
      <p className="mt-2 text-lg font-medium text-slate-100">{value}</p>
    </div>
  );
}
