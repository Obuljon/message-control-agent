import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Download,
  Loader2,
  MessageCircleQuestion,
  Paperclip,
  Plus,
  Send,
  Trash2,
  X,
} from "lucide-react";
import { Button } from "../App";
import { InfoTip } from "./InfoTip";
import { useI18n, type MessageKey } from "../lib/i18n";
import {
  AUTO_DISMISS_MS,
  KIND_LABEL,
  assistantClient,
  isDismissible,
  candidateDetails,
  draftTitle,
  scheduleText,
  wholeNumber,
} from "../lib/assistant";
import {
  assistantAttach,
  assistantCancel,
  assistantChoose,
  assistantCreate,
  assistantDrop,
  assistantEdit,
  assistantOptions,
  assistantSaveTemplate,
  assistantSend,
  assistantView,
  type AssistantCandidate,
  type AssistantDraft,
  type AssistantPatch,
  type AssistantRef,
  type AssistantReport,
  type AssistantView,
  type DraftKind,
  type DraftRepeat,
} from "../lib/runtime";

const EXAMPLES: MessageKey[] = [
  "Every day at 9:00 remind the sales group to send their report",
  "Ask Aziz in a chat when the website design will be ready",
  "Remind me on Friday at 17:00 to check the weekly results",
  "How does the Auto mode for replies work?",
];

/** Notices closed by the owner or by the timer; kept while the app runs so
 * they do not come back when the page is opened again. */
const dismissedEntries = new Set<number>();

function errorText(reason: unknown, fallback: string): string {
  return typeof reason === "string" && reason.trim() ? reason : fallback;
}

export function TaskAssistantPage() {
  const { t, tx, language } = useI18n();
  const [view, setView] = useState<AssistantView | null>(null);
  const [input, setInput] = useState("");
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const [panelOpen, setPanelOpen] = useState(true);
  const [, setDismissals] = useState(0);
  const dismiss = useCallback((id: number) => {
    dismissedEntries.add(id);
    setDismissals((count) => count + 1);
  }, []);
  const listRef = useRef<HTMLDivElement | null>(null);
  const client = useCallback(() => assistantClient(language), [language]);

  const run = useCallback(
    (action: () => Promise<AssistantView>) => {
      setWorking(true);
      setError("");
      return action()
        .then((next) => setView(next))
        .catch((reason: unknown) => setError(errorText(reason, t("The action failed."))))
        .finally(() => setWorking(false));
    },
    [t],
  );

  useEffect(() => {
    void assistantView(client())
      .then(setView)
      .catch((reason: unknown) => setError(errorText(reason, t("The assistant could not be loaded."))));
  }, [client, t]);

  const entries = (view?.entries ?? []).filter((entry) => !dismissedEntries.has(entry.id));
  const autoClose = entries.filter(isDismissible).map((entry) => entry.id).join(",");
  // Confirmation notices close on their own after a few seconds.
  useEffect(() => {
    if (!autoClose) return;
    const timers = autoClose
      .split(",")
      .map((id) => window.setTimeout(() => dismiss(Number(id)), AUTO_DISMISS_MS));
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, [autoClose, dismiss]);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight, behavior: "smooth" });
  }, [view?.entries.length, view?.report?.id, working]);

  const send = (text: string) => {
    const trimmed = text.trim();
    if (!trimmed || working) return;
    setInput("");
    void run(() => assistantSend(client(), trimmed));
  };
  const onKey = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      send(input);
    }
  };
  const attach = () => {
    const text = input.trim();
    setInput("");
    void run(() => assistantAttach(client(), text || null));
  };
  const saveTemplate = () => {
    setError("");
    void assistantSaveTemplate(language).catch((reason: unknown) =>
      setError(errorText(reason, t("The template could not be saved."))),
    );
  };
  const edit = (patch: AssistantPatch) => void run(() => assistantEdit(client(), patch));
  const choose = (draft: string, slot: string, candidate: number) =>
    void run(() => assistantChoose(client(), draft, slot, candidate));
  const drop = (draft: string, slot: string) => void run(() => assistantDrop(client(), draft, slot));

  const drafts = view?.drafts ?? [];
  const lastAssistant = [...entries].reverse().find((entry) => entry.role === "assistant");
  const showPanel = drafts.length > 0;

  return (
    <div className={showPanel && panelOpen ? "assistant-layout with-panel" : "assistant-layout"}>
      <section className="panel assistant-chat">
        <div className="panel-heading">
          <div>
            <span className="eyebrow">{t("Assistant")}</span>
            <h2>
              {t("Talk to WALL-E")}
              <InfoTip text={t("Write what you need in your own words. The assistant answers questions and fills in task forms; nothing is created until you check the report and press Create.")} />
            </h2>
          </div>
          <div className="control-row">
            <Button variant="ghost" icon={<Download size={15} />} onClick={saveTemplate}>
              {t("Download template")}
            </Button>
            {(entries.length > 0 || drafts.length > 0) && (
              <Button variant="ghost" icon={<X size={15} />} disabled={working} onClick={() => void run(() => assistantCancel(client()))}>
                {t("Start over")}
              </Button>
            )}
            {showPanel && (
              <Button variant="secondary" onClick={() => setPanelOpen((open) => !open)}>
                {panelOpen ? t("Hide forms") : t("Show forms ({count})", { count: drafts.length })}
              </Button>
            )}
          </div>
        </div>
        {view && !view.ai_available && (
          <p className="inline-message warning-text">
            {t("No AI connection yet: add one on the AI Models page. The Excel template still works without AI.")}
          </p>
        )}
        {view && !view.telegram_ready && (
          <p className="inline-message muted">
            {t("Telegram is not connected, so people and groups cannot be found yet. Reminders for yourself still work.")}
          </p>
        )}
        <div className="assistant-messages" ref={listRef} aria-live="polite">
          {entries.length === 0 && (
            <div className="assistant-bubble assistant">
              <p>{t("Hi! I am the WALL-E assistant. Tell me in your own words what should happen — who should get which task and when — and I will prepare the tasks with you. You can also ask me anything.")}</p>
              <div className="assistant-suggestions">
                {EXAMPLES.map((key) => (
                  <button key={key} className="filter-chip" disabled={working} onClick={() => send(t(key))}>
                    {t(key)}
                  </button>
                ))}
              </div>
            </div>
          )}
          {entries.map((entry) => (
            <div key={entry.id} className={`assistant-bubble ${entry.role}`} data-kind={entry.kind}>
              {entry.kind === "question" && <MessageCircleQuestion size={15} className="bubble-icon" />}
              {entry.kind === "created" && <CheckCircle2 size={15} className="bubble-icon" />}
              {isDismissible(entry) && (
                <button
                  className="icon-button bubble-close"
                  title={t("Close")}
                  aria-label={t("Close")}
                  onClick={() => dismiss(entry.id)}
                >
                  <X size={14} />
                </button>
              )}
              <p>{entry.role === "notice" ? tx(entry.text) : entry.text}</p>
              {entry === lastAssistant && entry.suggestions.length > 0 && (
                <div className="assistant-suggestions">
                  {entry.suggestions.map((suggestion) => (
                    <button key={suggestion} className="filter-chip" disabled={working} onClick={() => send(suggestion)}>
                      {suggestion}
                    </button>
                  ))}
                </div>
              )}
            </div>
          ))}
          {view?.report && (
            <ReportCard
              report={view.report}
              working={working}
              onCreate={() => void run(() => assistantCreate(client(), view.report?.id ?? ""))}
              onCancel={() => void run(() => assistantCancel(client()))}
            />
          )}
          {working && (
            <div className="assistant-bubble assistant thinking">
              <Loader2 size={15} className="spin" /> {t("Thinking…")}
            </div>
          )}
        </div>
        {error && (
          <p role="alert" className="inline-message warning-text">
            {tx(error)}
          </p>
        )}
        <div className="assistant-input">
          <button className="icon-button" title={t("Attach an Excel or Word file")} aria-label={t("Attach an Excel or Word file")} disabled={working} onClick={attach}>
            <Paperclip size={17} />
          </button>
          <textarea
            className="ui-input"
            rows={2}
            value={input}
            placeholder={t("Write a message… (Enter sends, Shift+Enter makes a new line)")}
            aria-label={t("Message to the assistant")}
            onChange={(event) => setInput(event.target.value)}
            onKeyDown={onKey}
          />
          <Button icon={<Send size={15} />} disabled={working || !input.trim()} onClick={() => send(input)}>
            {t("Send")}
          </Button>
        </div>
      </section>
      {showPanel && panelOpen && (
        <aside className="panel assistant-forms" aria-label={t("Task forms")}>
          <div className="panel-heading">
            <div>
              <span className="eyebrow">{t("Task forms")}</span>
              <h2>
                {t("{count} tasks being prepared", { count: drafts.length })}
                <InfoTip text={t("The forms fill in from the chat. You can change any field here; the assistant sees your changes.")} />
              </h2>
            </div>
            <Button variant="ghost" icon={<Plus size={15} />} disabled={working} onClick={() => edit({ draft: "new", kind: "check_in" })}>
              {t("Add")}
            </Button>
          </div>
          {drafts.map((draft) => (
            <DraftCard key={draft.id} draft={draft} working={working} onEdit={edit} onChoose={choose} onDrop={drop} />
          ))}
        </aside>
      )}
    </div>
  );
}

function ReportCard({
  report,
  working,
  onCreate,
  onCancel,
}: {
  report: AssistantReport;
  working: boolean;
  onCreate: () => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  return (
    <div className="assistant-report">
      <strong>{t("Final report")}</strong>
      <ol>
        {report.tasks.map((task) => (
          <li key={task.draft}>
            <div className="decision-head">
              <strong>{task.name}</strong>
              <span className="state-badge">{t(KIND_LABEL[task.kind])}</span>
            </div>
            {task.recipients.length > 0 && (
              <p>
                {task.group ? t("In the group {group}: ", { group: task.group }) : task.kind !== "notification" ? t("Directly: ") : ""}
                {task.recipients.join(", ")}
              </p>
            )}
            {task.kind === "notification" ? (
              <p className="mission-goal">{task.text}</p>
            ) : task.text ? (
              <p className="mission-goal">{t("Exact text: {text}", { text: task.text })}</p>
            ) : (
              <p className="mission-goal">{t("AI writes from the goal: {goal}", { goal: task.goal })}</p>
            )}
            <p className="muted">
              {scheduleText(task.schedule, t)} · {t("next: {runs}", { runs: task.next_runs.join(", ") })}
            </p>
            {task.kind === "check_in" && (
              <p className="muted">
                {t("Check after {check} min, {reminders} reminders every {interval} min, report after {close} h", {
                  check: task.check_after_minutes ?? 0,
                  reminders: task.reminders ?? 0,
                  interval: task.reminder_interval_minutes ?? 0,
                  close: task.close_after_hours ?? 0,
                })}
              </p>
            )}
            {task.kind === "conversation" && (
              <p className="muted">
                {t("Up to {max} messages, ends after {hours} h, follow-up after {nudge} h", {
                  max: task.max_messages ?? 0,
                  hours: task.duration_hours ?? 0,
                  nudge: task.nudge_hours ?? 0,
                })}
              </p>
            )}
          </li>
        ))}
      </ol>
      <p>
        {t("Total: {tasks} tasks, at most {messages} Telegram messages a day", {
          tasks: report.total_tasks,
          messages: report.messages_per_day,
        })}
      </p>
      <div className="control-row">
        <Button disabled={working} icon={<CheckCircle2 size={15} />} onClick={onCreate}>
          {t("Create")}
        </Button>
        <Button variant="ghost" disabled={working} onClick={onCancel}>
          {t("Cancel")}
        </Button>
      </div>
    </div>
  );
}

function NumberField({
  label,
  value,
  onCommit,
}: {
  label: MessageKey;
  value: number | null;
  onCommit: (value: number) => void;
}) {
  const { t } = useI18n();
  const [text, setText] = useState(value === null ? "" : String(value));
  // A new value from Rust replaces what is typed (derived state).
  const [seen, setSeen] = useState(value);
  if (seen !== value) {
    setSeen(value);
    setText(value === null ? "" : String(value));
  }
  return (
    <label className="assistant-field">
      <span>{t(label)}</span>
      <input
        className="ui-input"
        inputMode="numeric"
        value={text}
        placeholder={t("default")}
        onChange={(event) => setText(event.target.value)}
        onBlur={() => {
          const number = wholeNumber(text);
          if (number !== null && number !== value) onCommit(number);
        }}
      />
    </label>
  );
}

function TextField({
  label,
  value,
  multiline,
  placeholder,
  onCommit,
}: {
  label: MessageKey;
  value: string;
  multiline?: boolean;
  placeholder?: string;
  onCommit: (value: string) => void;
}) {
  const { t } = useI18n();
  const [text, setText] = useState(value);
  const [seen, setSeen] = useState(value);
  if (seen !== value) {
    setSeen(value);
    setText(value);
  }
  const commit = () => {
    if (text !== value) onCommit(text);
  };
  return (
    <label className="assistant-field">
      <span>{t(label)}</span>
      {multiline ? (
        <textarea className="ui-input" rows={3} value={text} placeholder={placeholder} onChange={(event) => setText(event.target.value)} onBlur={commit} />
      ) : (
        <input className="ui-input" value={text} placeholder={placeholder} onChange={(event) => setText(event.target.value)} onBlur={commit} />
      )}
    </label>
  );
}

function RefRow({
  label,
  item,
  slot,
  draft,
  working,
  onChoose,
  onDrop,
}: {
  label: string;
  item: AssistantRef;
  slot: string;
  draft: string;
  working: boolean;
  onChoose: (draft: string, slot: string, candidate: number) => void;
  onDrop?: () => void;
}) {
  const { t, tx, locale } = useI18n();
  const [options, setOptions] = useState<AssistantCandidate[] | null>(null);
  const [problem, setProblem] = useState("");
  const loadOptions = () => {
    setProblem("");
    void assistantOptions(draft, slot)
      .then(setOptions)
      .catch((reason: unknown) => setProblem(errorText(reason, t("The list could not be loaded."))));
  };
  return (
    <div className="assistant-ref" data-state={item.state}>
      <div className="decision-head">
        <span>
          <small className="muted">{label}</small>{" "}
          <strong>{item.state === "resolved" ? item.name : item.query}</strong>
        </span>
        <span className="state-badge" data-status={item.state === "resolved" ? "connected" : item.state === "pending" ? "pending" : "error"}>
          {item.state === "resolved"
            ? t("Found")
            : item.state === "pending"
              ? t("Searching…")
              : item.state === "choose"
                ? t("Choose one")
                : t("Not found")}
        </span>
        {onDrop && (
          <button className="icon-button" title={t("Remove")} aria-label={t("Remove")} disabled={working} onClick={onDrop}>
            <X size={14} />
          </button>
        )}
      </div>
      {item.state === "choose" && (
        <div className="assistant-choices">
          <small className="muted">{t("Several chats match “{name}”. Which one?", { name: item.query })}</small>
          {item.candidates.map((candidate) => (
            <button key={candidate.id} className="assistant-choice" disabled={working} onClick={() => onChoose(draft, slot, candidate.id)}>
              <strong>{candidate.name}</strong>
              <small className="muted">{candidateDetails(candidate, locale)}</small>
            </button>
          ))}
        </div>
      )}
      {item.state === "not_found" && (
        <div className="assistant-choices">
          {options === null ? (
            <Button variant="link" disabled={working} onClick={loadOptions}>
              {t("Pick by hand")}
            </Button>
          ) : (
            <select
              className="ui-input ui-select"
              defaultValue=""
              aria-label={t("Pick by hand")}
              onChange={(event) => {
                const id = Number(event.target.value);
                if (id) onChoose(draft, slot, id);
              }}
            >
              <option value="">{t("Choose…")}</option>
              {options.map((option) => (
                <option key={option.id} value={option.id}>
                  {option.name}
                </option>
              ))}
            </select>
          )}
          {problem && <small className="warning-text">{tx(problem)}</small>}
        </div>
      )}
    </div>
  );
}

function DraftCard({
  draft,
  working,
  onEdit,
  onChoose,
  onDrop,
}: {
  draft: AssistantDraft;
  working: boolean;
  onEdit: (patch: AssistantPatch) => void;
  onChoose: (draft: string, slot: string, candidate: number) => void;
  onDrop: (draft: string, slot: string) => void;
}) {
  const { t, tx } = useI18n();
  const [open, setOpen] = useState(true);
  const [person, setPerson] = useState("");
  const patch = (change: AssistantPatch) => onEdit({ draft: draft.id, ...change });
  const schedule = draft.schedule;
  const ready = draft.missing.length === 0;
  const missingFields = useMemo(() => draft.missing.filter((item) => !item.choice), [draft.missing]);
  return (
    <article className="assistant-draft" data-ready={ready}>
      <div className="decision-head">
        <button className="link-like" onClick={() => setOpen((value) => !value)} aria-expanded={open}>
          {open ? <ChevronUp size={14} /> : <ChevronDown size={14} />} <strong>{draftTitle(draft, t)}</strong>
        </button>
        <span className="state-badge" data-status={ready ? "connected" : "pending"}>
          {ready ? t("Ready") : t("{count} to fill", { count: draft.missing.length })}
        </span>
        <button className="icon-button" title={t("Remove this task")} aria-label={t("Remove this task")} disabled={working} onClick={() => onDrop(draft.id, "draft")}>
          <Trash2 size={14} />
        </button>
      </div>
      {draft.source && <small className="muted">{draft.source}</small>}
      {open && (
        <div className="assistant-draft-body">
          <label className="assistant-field">
            <span>{t("Kind")}</span>
            <select
              className="ui-input ui-select"
              value={draft.kind ?? ""}
              onChange={(event) => event.target.value && patch({ kind: event.target.value as DraftKind })}
            >
              <option value="">{t("Choose…")}</option>
              {(Object.keys(KIND_LABEL) as DraftKind[]).map((kind) => (
                <option key={kind} value={kind}>
                  {t(KIND_LABEL[kind])}
                </option>
              ))}
            </select>
          </label>
          <TextField label="Task name" value={draft.name} placeholder={t("From the goal")} onCommit={(name) => patch({ name })} />
          <fieldset className="assistant-schedule">
            <legend>{t("Schedule")}: {scheduleText(schedule, t)}</legend>
            <select
              className="ui-input ui-select"
              aria-label={t("Repeat")}
              value={schedule.repeat ?? ""}
              onChange={(event) => event.target.value && patch({ schedule: { repeat: event.target.value as DraftRepeat } })}
            >
              <option value="">{t("How often?")}</option>
              <option value="once">{t("Once")}</option>
              <option value="daily">{t("Every day")}</option>
              <option value="weekly">{t("Every week")}</option>
              <option value="hourly">{t("Every N hours")}</option>
            </select>
            {schedule.repeat === "once" && (
              <input type="date" className="ui-input" aria-label={t("Date")} value={schedule.date ?? ""} onChange={(event) => event.target.value && patch({ schedule: { date: event.target.value } })} />
            )}
            {schedule.repeat === "weekly" && (
              <select className="ui-input ui-select" aria-label={t("Weekday")} value={schedule.weekday ?? ""} onChange={(event) => event.target.value && patch({ schedule: { weekday: Number(event.target.value) } })}>
                <option value="">{t("Weekday")}</option>
                {(["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"] as MessageKey[]).map((day, index) => (
                  <option key={day} value={index + 1}>
                    {t(day)}
                  </option>
                ))}
              </select>
            )}
            {schedule.repeat === "hourly" && (
              <NumberField label="Every N hours" value={schedule.every_hours ?? null} onCommit={(every_hours) => patch({ schedule: { every_hours } })} />
            )}
            {schedule.repeat && (
              <input type="time" className="ui-input" aria-label={t("Time")} value={schedule.time ?? ""} onChange={(event) => event.target.value && patch({ schedule: { time: event.target.value } })} />
            )}
          </fieldset>
          {draft.kind === "check_in" && (
            <label className="assistant-field">
              <span>{t("Send to")}</span>
              <select className="ui-input ui-select" value={draft.delivery ?? ""} onChange={(event) => event.target.value && patch({ delivery: event.target.value as "group" | "direct" })}>
                <option value="">{t("Choose…")}</option>
                <option value="group">{t("A group (post with mentions)")}</option>
                <option value="direct">{t("Each person directly")}</option>
              </select>
            </label>
          )}
          {draft.kind === "check_in" && draft.delivery === "group" &&
            (draft.group ? (
              <RefRow label={t("Group")} item={draft.group} slot="group" draft={draft.id} working={working} onChoose={onChoose} />
            ) : (
              <TextField label="Group" value="" placeholder={t("Group name")} onCommit={(group) => group.trim() && patch({ group })} />
            ))}
          {draft.kind === "check_in" && draft.delivery === "group" && (
            <label className="task-select-all">
              <input
                type="checkbox"
                checked={draft.everyone}
                disabled={working}
                onChange={(event) => patch({ everyone: event.target.checked })}
              />
              {t("Everyone except the owner, admins and bots")}
              <InfoTip text={t("WALL-E loads the group's members itself, so nobody's name or username is needed. You can still remove someone from the list below.")} />
            </label>
          )}
          {draft.everyone && draft.kind === "check_in" && draft.delivery === "group" && (
            <small className="muted">
              {draft.everyone_loaded
                ? t("{count} members chosen", { count: draft.people.length })
                : t("Members will be loaded once the group is found.")}
            </small>
          )}
          {(draft.kind === "check_in" || draft.kind === "conversation") && (
            <div className="assistant-people">
              {draft.people.map((item, index) => (
                <RefRow
                  key={`${item.query}-${index}`}
                  label={t("Person")}
                  item={item}
                  slot={String(index)}
                  draft={draft.id}
                  working={working}
                  onChoose={onChoose}
                  onDrop={() => onDrop(draft.id, String(index))}
                />
              ))}
              {(draft.kind === "check_in" || draft.people.length === 0) && (
                <div className="control-row">
                  <input
                    className="ui-input"
                    value={person}
                    placeholder={t("Name or @username")}
                    aria-label={t("Add a person")}
                    onChange={(event) => setPerson(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" && person.trim()) {
                        patch({ add_people: [person.trim()] });
                        setPerson("");
                      }
                    }}
                  />
                  <Button
                    variant="secondary"
                    disabled={working || !person.trim()}
                    onClick={() => {
                      patch({ add_people: [person.trim()] });
                      setPerson("");
                    }}
                  >
                    {t("Add")}
                  </Button>
                </div>
              )}
            </div>
          )}
          {draft.kind === "notification" ? (
            <>
              <TextField label="Notification title" value={draft.title} onCommit={(title) => patch({ title })} />
              <TextField label="Notification message" value={draft.body} multiline onCommit={(body) => patch({ body })} />
            </>
          ) : draft.kind ? (
            <>
              <TextField label="The work" value={draft.goal} multiline onCommit={(goal) => patch({ goal })} />
              <TextField label="Exact message (optional)" value={draft.message} multiline placeholder={t("Leave empty and the AI writes it from the description.")} onCommit={(message) => patch({ message })} />
            </>
          ) : null}
          {draft.kind === "check_in" && (
            <div className="assistant-numbers">
              <NumberField label="Check after (minutes)" value={draft.check_after_minutes} onCommit={(value) => patch({ check_after_minutes: value })} />
              <NumberField label="Reminders" value={draft.reminders} onCommit={(value) => patch({ reminders: value })} />
              <NumberField label="Between reminders (minutes)" value={draft.reminder_interval_minutes} onCommit={(value) => patch({ reminder_interval_minutes: value })} />
              <NumberField label="Report after (hours)" value={draft.close_after_hours} onCommit={(value) => patch({ close_after_hours: value })} />
            </div>
          )}
          {draft.kind === "conversation" && (
            <div className="assistant-numbers">
              <NumberField label="Messages at most" value={draft.max_messages} onCommit={(value) => patch({ max_messages: value })} />
              <NumberField label="Ends after (hours)" value={draft.duration_hours} onCommit={(value) => patch({ duration_hours: value })} />
              <NumberField label="Follow-up after (hours)" value={draft.nudge_hours} onCommit={(value) => patch({ nudge_hours: value })} />
            </div>
          )}
          {missingFields.length > 0 && (
            <ul className="assistant-missing">
              {missingFields.map((item, index) => (
                <li key={`${item.field}-${index}`}>
                  {tx(item.problem)}
                  {item.allowed ? <small className="muted"> ({tx(item.allowed)})</small> : null}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </article>
  );
}
