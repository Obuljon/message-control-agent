import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Download,
  History,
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
  HISTORY_RESULT,
  KIND_LABEL,
  THEME_EVENT,
  assistantClient,
  isDismissible,
  atQuery,
  candidateDetails,
  commandQuery,
  commandText,
  confirmLabels,
  confirmWait,
  draftTitle,
  filterCommands,
  insertPick,
  secondsLeft,
  sendableWhileWorking,
  scheduleText,
  wholeNumber,
} from "../lib/assistant";
import {
  assistantAttach,
  assistantCancel,
  assistantChoose,
  assistantCommands,
  assistantConfirm,
  assistantCreate,
  assistantDrop,
  assistantEdit,
  assistantHistory,
  assistantOptions,
  assistantPeople,
  assistantPick,
  assistantUnpick,
  assistantSaveTemplate,
  assistantSend,
  assistantSendCancel,
  assistantSendRetry,
  assistantView,
  onAssistantChanged,
  type AssistantConfirm,
  type AssistantHistoryRow,
  type AssistantOutgoing,
  type AssistantCandidate,
  type AssistantCommand,
  type AssistantPickOption,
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
  "How do I connect my Telegram account?",
];

/** Notices closed by the owner or by the timer; kept while the app runs so
 * they do not come back when the page is opened again. */
const dismissedEntries = new Set<number>();

function errorText(reason: unknown, fallback: string): string {
  return typeof reason === "string" && reason.trim() ? reason : fallback;
}

export function TaskAssistantPage() {
  const { t, tx, language, locale, setLanguage } = useI18n();
  const [view, setView] = useState<AssistantView | null>(null);
  const [input, setInput] = useState("");
  const [working, setWorking] = useState(false);
  const [error, setError] = useState("");
  const [panelOpen, setPanelOpen] = useState(true);
  const [tab, setTab] = useState<"chat" | "history">("chat");
  const [, setDismissals] = useState(0);
  const dismiss = useCallback((id: number) => {
    dismissedEntries.add(id);
    setDismissals((count) => count + 1);
  }, []);
  const listRef = useRef<HTMLDivElement | null>(null);
  const client = useCallback(() => assistantClient(language), [language]);
  const [commands, setCommands] = useState<AssistantCommand[]>([]);
  const [pick, setPick] = useState(0);
  const [listClosed, setListClosed] = useState(false);
  useEffect(() => {
    void assistantCommands(language)
      .then(setCommands)
      .catch(() => setCommands([]));
  }, [language]);
  const query = listClosed ? null : commandQuery(input);
  const matches = query === null ? [] : filterCommands(commands, query);
  const exact = query !== null && commands.some((command) => command.name === query || command.alias === query);
  // The @ list: chats and groups searched in Rust as the owner types.
  const [people, setPeople] = useState<AssistantPickOption[]>([]);
  const peopleQuery = listClosed || query !== null ? null : atQuery(input);
  useEffect(() => {
    if (peopleQuery === null) return;
    let active = true;
    const timer = window.setTimeout(() => {
      void assistantPeople(peopleQuery)
        .then((found) => {
          if (active) setPeople(found);
        })
        .catch(() => {
          if (active) setPeople([]);
        });
    }, 250);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [peopleQuery]);
  const shownPeople = peopleQuery === null ? [] : people;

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

  // Language and theme live in the window; Rust only says what to apply.
  const clientAction = view?.client_action;
  useEffect(() => {
    if (!clientAction) return;
    if (clientAction.kind === "language") setLanguage(clientAction.value);
    else window.dispatchEvent(new CustomEvent(THEME_EVENT, { detail: clientAction.value }));
  }, [clientAction, setLanguage]);

  useEffect(() => {
    void assistantView(client())
      .then(setView)
      .catch((reason: unknown) => setError(errorText(reason, t("The assistant could not be loaded."))));
  }, [client, t]);

  // A held /send went out (or failed) without a click: read the view again.
  useEffect(() => {
    const unlisten = onAssistantChanged(() => {
      void assistantView(client())
        .then(setView)
        .catch(() => undefined);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client]);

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
    if (!trimmed) return;
    if (working) {
      // Commands (/stop, /pause) get through while the AI is still busy.
      if (!sendableWhileWorking(trimmed)) return;
      setInput("");
      void assistantSend(client(), trimmed)
        .then(setView)
        .catch((reason: unknown) => setError(errorText(reason, t("The action failed."))));
      return;
    }
    setInput("");
    void run(() => assistantSend(client(), trimmed));
  };
  const chooseCommand = (command: AssistantCommand) => {
    setInput(commandText(command));
    setPick(0);
  };
  const onInput = (value: string) => {
    setInput(value);
    setPick(0);
    setListClosed(false);
  };
  const choosePerson = (option: AssistantPickOption) => {
    setPick(0);
    void assistantPick(client(), option.id)
      .then((next) => {
        setView(next);
        const picked = next.picks.find((item) => item.id === option.id);
        if (picked) setInput((current) => insertPick(current, picked.token));
      })
      .catch((reason: unknown) => setError(errorText(reason, t("The action failed."))));
  };
  // One list at a time: commands while "/word" is typed, else people for "@word".
  const listLength = matches.length > 0 ? matches.length : shownPeople.length;
  const onKey = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (listLength > 0) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : listLength - 1;
        setPick((current) => (current + step) % listLength);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        setListClosed(true);
        return;
      }
      const picksCommand = matches.length > 0 && !exact;
      if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey && (picksCommand || matches.length === 0))) {
        event.preventDefault();
        const at = Math.min(pick, listLength - 1);
        if (matches.length > 0) chooseCommand(matches[at]);
        else choosePerson(shownPeople[at]);
        return;
      }
    }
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
            <Button
              variant={tab === "history" ? "secondary" : "ghost"}
              icon={<History size={15} />}
              onClick={() => setTab((current) => (current === "history" ? "chat" : "history"))}
            >
              {tab === "history" ? t("Back to chat") : t("History")}
            </Button>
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
        {tab === "history" && <HistoryList />}
        <div className="assistant-messages" ref={listRef} aria-live="polite" hidden={tab === "history"}>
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
          {view?.confirm && (
            <ConfirmCard
              key={view.confirm.id}
              confirm={view.confirm}
              working={working}
              onAnswer={(accept) => {
                const id = view.confirm?.id ?? "";
                void run(() => assistantConfirm(client(), id, accept));
              }}
            />
          )}
          {view?.outgoing && (
            <OutgoingBar
              key={view.outgoing.key + view.outgoing.state}
              outgoing={view.outgoing}
              working={working}
              onCancel={(key) => void run(() => assistantSendCancel(client(), key))}
              onRetry={(key) => void run(() => assistantSendRetry(client(), key))}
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
        {matches.length > 0 && (
          <ul className="command-list" role="listbox" aria-label={t("Commands")}>
            {matches.map((command, index) => (
              <li
                key={command.name}
                role="option"
                aria-selected={index === Math.min(pick, matches.length - 1)}
                className={index === Math.min(pick, matches.length - 1) ? "active" : undefined}
                onMouseDown={(event) => {
                  event.preventDefault();
                  chooseCommand(command);
                }}
              >
                <strong>/{command.alias ?? command.name}</strong>
                {command.alias && <span className="muted"> /{command.name}</span>}
                <span className="command-description"> — {command.description}</span>
                {command.readiness === "page" && <span className="state-badge">{t("on its page")}</span>}
                {command.needs_ai && <span className="state-badge">{t("needs AI")}</span>}
              </li>
            ))}
          </ul>
        )}
        {matches.length === 0 && shownPeople.length > 0 && (
          <ul className="command-list" role="listbox" aria-label={t("People")}>
            {shownPeople.map((option, index) => (
              <li
                key={option.id}
                role="option"
                aria-selected={index === Math.min(pick, shownPeople.length - 1)}
                className={index === Math.min(pick, shownPeople.length - 1) ? "active" : undefined}
                onMouseDown={(event) => {
                  event.preventDefault();
                  choosePerson(option);
                }}
              >
                <strong>{option.name}</strong>
                {option.group && <span className="state-badge">{t("Group")}</span>}
                <span className="command-description">
                  {candidateDetails(option, locale)}
                </span>
              </li>
            ))}
          </ul>
        )}
        {(view?.picks.length ?? 0) > 0 && (
          <div className="pick-chips" aria-label={t("People")}>
            {view?.picks.map((item) => (
              <span key={item.token} className="filter-chip" title={item.name}>
                {item.token}
                {item.group ? ` · ${t("Group")}` : ""}
                <button
                  className="icon-button"
                  title={t("Remove")}
                  aria-label={t("Remove")}
                  onClick={() => void run(() => assistantUnpick(client(), item.token))}
                >
                  <X size={12} />
                </button>
              </span>
            ))}
          </div>
        )}
        <div className="assistant-input">
          <button className="icon-button" title={t("Attach an Excel or Word file")} aria-label={t("Attach an Excel or Word file")} disabled={working} onClick={attach}>
            <Paperclip size={17} />
          </button>
          <textarea
            className="ui-input"
            rows={2}
            value={input}
            placeholder={t("Write a message… (Enter sends, Shift+Enter makes a new line, / commands, @ people)")}
            aria-label={t("Message to the assistant")}
            onChange={(event) => onInput(event.target.value)}
            onKeyDown={onKey}
            autoFocus
            aria-expanded={matches.length > 0}
            aria-autocomplete="list"
          />
          <Button
            icon={<Send size={15} />}
            disabled={(working && !sendableWhileWorking(input)) || !input.trim()}
            onClick={() => send(input)}
          >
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

/** An inline confirmation (ADR-0039 point 3). A deletion's red button works
 * only after a short delay; Rust checks the delay again. */
function ConfirmCard({
  confirm,
  working,
  onAnswer,
}: {
  confirm: AssistantConfirm;
  working: boolean;
  onAnswer: (accept: boolean) => void;
}) {
  const { t } = useI18n();
  const [shownAt] = useState(() => Date.now());
  const [now, setNow] = useState(shownAt);
  const wait = confirmWait(confirm.risk, shownAt, now);
  useEffect(() => {
    if (wait === 0) return;
    const timer = window.setTimeout(() => setNow(Date.now()), 250);
    return () => window.clearTimeout(timer);
  }, [wait, now]);
  const labels = confirmLabels(confirm.command, confirm.risk);
  return (
    <div className="assistant-report assistant-confirm" data-risk={confirm.risk} role="alertdialog" aria-label={confirm.text}>
      <p>{confirm.text}</p>
      <div className="control-row">
        <Button
          variant={confirm.risk === "destructive" ? "danger" : "primary"}
          disabled={working || wait > 0}
          onClick={() => onAnswer(true)}
        >
          {wait > 0 ? t("Delete ({seconds})", { seconds: wait }) : t(labels.yes)}
        </Button>
        <Button variant="secondary" disabled={working} onClick={() => onAnswer(false)}>
          {t(labels.no)}
        </Button>
      </div>
    </div>
  );
}

/** A confirmed /send: the countdown with Cancel, then sending or the failure
 * with Retry (same key, so it cannot go out twice). */
function OutgoingBar({
  outgoing,
  working,
  onCancel,
  onRetry,
}: {
  outgoing: AssistantOutgoing;
  working: boolean;
  onCancel: (key: string) => void;
  onRetry: (key: string) => void;
}) {
  const { t, tx } = useI18n();
  const [now, setNow] = useState(() => Date.now());
  const left = secondsLeft(outgoing.due_ms, now);
  const held = outgoing.state === "held";
  useEffect(() => {
    if (!held || left === 0) return;
    const timer = window.setTimeout(() => setNow(Date.now()), 250);
    return () => window.clearTimeout(timer);
  }, [held, left, now]);
  const name = outgoing.group ? `${outgoing.title} (${t("Group")})` : outgoing.title;
  return (
    <div className="assistant-report assistant-confirm" data-risk="people" role="status">
      {held && <p>{t("Sending to {name} in {seconds} s", { name, seconds: left })}</p>}
      {outgoing.state === "sending" && (
        <p>
          <Loader2 size={15} className="spin" /> {t("Sending to {name}…", { name })}
        </p>
      )}
      {outgoing.state === "failed" && (
        <p className="warning-text">
          {t("Not sent to {name}: {reason}", { name, reason: tx(outgoing.reason ?? "") })}
        </p>
      )}
      {(held || outgoing.state === "failed") && (
        <div className="control-row">
          {outgoing.state === "failed" && (
            <Button disabled={working} onClick={() => onRetry(outgoing.key)}>
              {t("Retry")}
            </Button>
          )}
          <Button variant="secondary" disabled={working} onClick={() => onCancel(outgoing.key)}>
            {t("Cancel")}
          </Button>
        </div>
      )}
    </div>
  );
}

/** The History tab: assistant commands of the last 30 days (ADR-0039). */
function HistoryList() {
  const { t, tx, locale } = useI18n();
  const [rows, setRows] = useState<AssistantHistoryRow[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    void assistantHistory()
      .then((found) => {
        if (active) setRows(found);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorText(reason, t("the history could not be read")));
      });
    return () => {
      active = false;
    };
  }, [t]);
  return (
    <div className="assistant-history">
      <p className="muted">{t("Commands from the chat in the last 30 days. Message texts and notes are not kept here.")}</p>
      {error && <p role="alert" className="inline-message warning-text">{tx(error)}</p>}
      {rows === null && !error && <Loader2 size={15} className="spin" />}
      {rows !== null && rows.length === 0 && <p className="muted">{t("No commands yet.")}</p>}
      {rows !== null && rows.length > 0 && (
        <table className="history-table">
          <thead>
            <tr>
              <th>{t("When")}</th>
              <th>{t("Command")}</th>
              <th>{t("Risk")}</th>
              <th>{t("Target")}</th>
              <th>{t("Result")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id} data-result={row.result}>
                <td>{new Date(row.at).toLocaleString(locale)}</td>
                <td>/{row.command}</td>
                <td data-risk={row.risk}>{row.risk}</td>
                <td>{row.target}</td>
                <td>{HISTORY_RESULT[row.result] ? t(HISTORY_RESULT[row.result]) : row.result}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
