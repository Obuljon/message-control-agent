import { useEffect, useMemo, useState } from "react";
import { MessagesSquare, Sparkles } from "lucide-react";
import { Button, EmptyState, Field } from "../App";
import { InfoTip } from "./InfoTip";
import { useI18n, type MessageKey } from "../lib/i18n";
import {
  MISSION_LIMITS,
  MISSION_STATUS,
  isOpenMission,
  mergeMission,
  type MissionForm,
} from "../lib/missions";
import {
  deleteTelegramMission,
  draftTelegramChatAiNote,
  getTelegramAccounts,
  getTelegramChatAiNote,
  getTelegramChats,
  listTelegramMissions,
  onTelegramMission,
  resumeTelegramMission,
  setTelegramChatAiNote,
  stopTelegramMission,
  type MissionStepKind,
  type TelegramAccountSummary,
  type TelegramClientChat,
  type TelegramMission,
} from "../lib/runtime";

const NOTE_LIMIT = 1000;

function errorText(reason: unknown, fallback: string): string {
  return typeof reason === "string" && reason.trim() ? reason : fallback;
}

/**
 * Fields of a conversation task (ADR-0034) inside the task form: which chat,
 * what to talk about, the limits, and the note about the person.
 */
export function MissionFields({
  form,
  onChange,
}: {
  form: MissionForm;
  onChange: (form: MissionForm) => void;
}) {
  const { t, tx } = useI18n();
  const [accounts, setAccounts] = useState<TelegramAccountSummary[]>([]);
  const [chats, setChats] = useState<TelegramClientChat[]>([]);
  const [filter, setFilter] = useState("");
  const [loadError, setLoadError] = useState("");
  const set = (patch: Partial<MissionForm>) => onChange({ ...form, ...patch });

  useEffect(() => {
    let active = true;
    void getTelegramAccounts()
      .then((list) => {
        if (!active) return;
        const signedIn = list.filter((account) => account.authenticated);
        setAccounts(signedIn);
        if (!form.accountId && signedIn.length > 0) {
          onChange({ ...form, accountId: signedIn[0].account_id });
        }
      })
      .catch((reason: unknown) => {
        if (active) setLoadError(errorText(reason, t("Telegram accounts could not be loaded.")));
      });
    return () => {
      active = false;
    };
    // Accounts load once; the form is only read for its first account.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [t]);

  useEffect(() => {
    if (!form.accountId) return;
    let active = true;
    void getTelegramChats(form.accountId)
      .then((list) => {
        if (active) setChats(list.filter((chat) => chat.kind === "direct"));
      })
      .catch((reason: unknown) => {
        if (active) setLoadError(errorText(reason, t("Telegram chats could not be loaded.")));
      });
    return () => {
      active = false;
    };
  }, [form.accountId, t]);

  const visibleChats = useMemo(() => {
    const query = filter.trim().toLowerCase();
    const list = query ? chats.filter((chat) => chat.title.toLowerCase().includes(query)) : chats;
    // Keep the chosen chat selectable even when it is filtered out or not loaded.
    if (form.chatId && !list.some((chat) => chat.chat_id === form.chatId)) {
      return [
        {
          account_id: form.accountId,
          chat_id: form.chatId,
          title: form.chatTitle || form.chatId,
          kind: "direct" as const,
          unread_count: 0,
        },
        ...list,
      ];
    }
    return list;
  }, [chats, filter, form.accountId, form.chatId, form.chatTitle]);

  return (
    <div className="mission-fields">
      <div className="form-grid two">
        {accounts.length > 1 && (
          <Field label={t("Telegram account")}
          info={t("The signed-in Telegram account the conversation is written from.")}>
            <select
              aria-label={t("Telegram account")}
              className="ui-input ui-select"
              value={form.accountId}
              onChange={(event) =>
                set({ accountId: event.target.value, chatId: "", chatTitle: "" })
              }
            >
              {accounts.map((account) => (
                <option key={account.account_id} value={account.account_id}>
                  {account.label}
                </option>
              ))}
            </select>
          </Field>
        )}
        <Field label={t("Find a chat")}
          info={t("Type part of a name to filter the list of one-to-one chats.")}>
          <input
            aria-label={t("Find a chat")}
            className="ui-input"
            value={filter}
            placeholder={t("Name")}
            onChange={(event) => setFilter(event.target.value)}
          />
        </Field>
        <Field label={t("Person")}
          info={t("The one-to-one chat the AI will talk in. Only people: no groups or channels.")}>
          <select
            aria-label={t("Person")}
            className="ui-input ui-select"
            value={form.chatId}
            onChange={(event) => {
              const chat = visibleChats.find((item) => item.chat_id === event.target.value);
              set({ chatId: event.target.value, chatTitle: chat?.title ?? "" });
            }}
          >
            <option value="">{t("Choose a one-to-one chat")}</option>
            {visibleChats.map((chat) => (
              <option key={chat.chat_id} value={chat.chat_id}>
                {chat.title}
              </option>
            ))}
          </select>
        </Field>
      </div>
      {loadError && (
        <p role="alert" className="inline-message warning-text">
          {tx(loadError)}
        </p>
      )}
      <Field label={t("Topic and goal")}
          info={`${t("At the scheduled time the AI writes to this person about your topic, answers each reply, asks you when a decision is needed and sends you a summary at the end.")} ${t("What the conversation is about and what you want from it. The AI stays on this topic, agrees only to what you allow here and asks you about everything else.")}`}>
        <textarea
          aria-label={t("Topic and goal")}
          className="ui-input"
          rows={4}
          maxLength={MISSION_LIMITS.goal}
          value={form.goal}
          placeholder={t("For example: find out when the website design will be ready and agree on a deadline. You may agree to any day this week.")}
          onChange={(event) => set({ goal: event.target.value })}
        />
      </Field>
      <Field label={t("First message (optional)")}
          info={t("Sent exactly as written when the task starts. Leave it empty and the AI writes the first message from the goal and recent messages.")}>
        <textarea
          aria-label={t("First message (optional)")}
          className="ui-input"
          rows={2}
          maxLength={MISSION_LIMITS.opening}
          value={form.opening}
          placeholder={t("Leave empty and the AI writes it from the topic.")}
          onChange={(event) => set({ opening: event.target.value })}
        />
      </Field>
      <div className="form-grid three">
        <Field label={t("AI messages at most")}
          info={t("The most messages the AI may send in this conversation, the first one included (1–30). The task finishes when the limit is reached.")}>
          <input
            aria-label={t("AI messages at most")}
            className="ui-input"
            type="number"
            min={1}
            max={MISSION_LIMITS.maxMessages}
            value={form.maxMessages}
            onChange={(event) => set({ maxMessages: event.target.value })}
          />
        </Field>
        <Field label={t("Ends after (hours)")}
          info={t("The conversation task closes this many hours after it starts (1–168), even if it is not finished.")}>
          <input
            aria-label={t("Ends after (hours)")}
            className="ui-input"
            type="number"
            min={1}
            max={MISSION_LIMITS.maxHours}
            value={form.durationHours}
            onChange={(event) => set({ durationHours: event.target.value })}
          />
        </Field>
        <Field label={t("Follow-up after silence (hours, 0 = off)")}
          info={t("If the person does not answer for this many hours, the AI sends one reminder. 0 turns it off. It must be shorter than the end time.")}>
          <input
            aria-label={t("Follow-up after silence (hours, 0 = off)")}
            className="ui-input"
            type="number"
            min={0}
            max={MISSION_LIMITS.maxNudgeHours}
            value={form.nudgeHours}
            onChange={(event) => set({ nudgeHours: event.target.value })}
          />
        </Field>
      </div>
      {form.accountId && form.chatId && (
        <PersonNote
          key={`${form.accountId}:${form.chatId}`}
          accountId={form.accountId}
          chatId={form.chatId}
          title={form.chatTitle}
        />
      )}
    </div>
  );
}

/** The note about the person ("contact card"), with an AI draft. */
function PersonNote({
  accountId,
  chatId,
  title,
}: {
  accountId: string;
  chatId: string;
  title: string;
}) {
  const { t, tx } = useI18n();
  const [note, setNote] = useState("");
  const [saved, setSaved] = useState("");
  const [busy, setBusy] = useState<"" | "load" | "draft" | "save">("load");
  const [message, setMessage] = useState("");

  useEffect(() => {
    let active = true;
    void getTelegramChatAiNote(accountId, chatId)
      .then((text) => {
        if (!active) return;
        setNote(text);
        setSaved(text);
      })
      .catch((reason: unknown) => {
        if (active) setMessage(errorText(reason, t("The note could not be loaded.")));
      })
      .finally(() => {
        if (active) setBusy("");
      });
    return () => {
      active = false;
    };
  }, [accountId, chatId, t]);

  const draft = () => {
    setBusy("draft");
    setMessage("");
    void draftTelegramChatAiNote(accountId, chatId, note)
      .then((text) => {
        setNote(text);
        setMessage(t("Draft ready. Check it and save."));
      })
      .catch((reason: unknown) => setMessage(errorText(reason, t("The draft could not be written."))))
      .finally(() => setBusy(""));
  };
  const save = () => {
    setBusy("save");
    setMessage("");
    void setTelegramChatAiNote(accountId, chatId, note)
      .then((text) => {
        setNote(text);
        setSaved(text);
        setMessage(t("Saved."));
      })
      .catch((reason: unknown) => setMessage(errorText(reason, t("The note could not be saved."))))
      .finally(() => setBusy(""));
  };

  return (
    <section className="mission-note" aria-label={t("About this person")}>
      <div className="mission-note-head">
        <strong>
          {t("About {name} (for AI)", { name: title || chatId })}
          <InfoTip text={t("Saved in protected storage. It is sent to your AI provider with this person's automatic replies and conversation tasks. The AI draft reads this chat's recent messages.")} />
        </strong>
        <span className="field-hint">
          {note.length}/{NOTE_LIMIT}
        </span>
      </div>
      <textarea
        aria-label={t("About this person")}
        className="ui-input"
        rows={3}
        maxLength={NOTE_LIMIT}
        value={note}
        disabled={busy === "load"}
        placeholder={t("Who they are to you, how you talk (formal or informal), what you usually discuss.")}
        onChange={(event) => setNote(event.target.value)}
      />
      <div className="control-row">
        <Button variant="secondary" icon={<Sparkles size={15} />} disabled={busy !== ""} onClick={draft}>
          {busy === "draft" ? t("Writing…") : t("Draft with AI")}
        </Button>
        <Button variant="secondary" disabled={busy !== "" || note === saved} onClick={save}>
          {busy === "save" ? t("Saving…") : t("Save note")}
        </Button>
        {message && (
          <span role="status" className="field-hint">
            {tx(message)}
          </span>
        )}
      </div>
    </section>
  );
}

const STEP_LABEL: Record<MissionStepKind, MessageKey> = {
  opened: "First message",
  replied: "Replied",
  nudged: "Follow-up",
  asked_owner: "Asked you",
  paused: "Paused",
  resumed: "Resumed",
  finished: "Finished",
  skipped: "Skipped",
  failed: "Failed",
  stopped: "Stopped",
};

/** Running and finished conversation tasks with their progress. */
export function MissionsPanel() {
  const { t, tx, locale } = useI18n();
  const [missions, setMissions] = useState<TelegramMission[]>([]);
  const [message, setMessage] = useState("");
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    let active = true;
    void listTelegramMissions()
      .then((list) => {
        if (!active) return;
        setMissions(list.reduce<TelegramMission[]>((acc, item) => mergeMission(acc, item), []));
      })
      .catch((reason: unknown) => {
        if (active) setMessage(errorText(reason, t("Conversation tasks could not be loaded.")));
      })
      .finally(() => {
        if (active) setLoaded(true);
      });
    const unlisten = onTelegramMission((mission) => {
      if (active) setMissions((current) => mergeMission(current, mission));
    }).catch(() => undefined);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.());
    };
  }, [t]);

  const act = (run: () => Promise<TelegramMission | void>, id: string) => {
    setMessage("");
    void run()
      .then((next) => {
        if (next) setMissions((current) => mergeMission(current, next));
        else setMissions((current) => current.filter((item) => item.id !== id));
      })
      .catch((reason: unknown) => setMessage(errorText(reason, t("The action failed."))));
  };
  const time = (ms: number) => new Date(ms).toLocaleString(locale);

  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">{t("AI agent")}</span>
          <h2>
            {t("Conversation tasks")}
            <InfoTip text={t("Each task talks to one person within its limits. Pausing automation or the emergency stop halts all of them.")} />
          </h2>
        </div>
      </div>
      {missions.length === 0 ? (
        <EmptyState
          icon={<MessagesSquare size={22} />}
          title={loaded ? t("No conversation tasks yet") : t("Loading…")}
          body={t("Create a task with the action “Conversation with a person (AI)”; it appears here when it starts.")}
        />
      ) : (
        <ol className="mission-list">
          {missions.slice(0, 30).map((mission) => {
            const status = MISSION_STATUS[mission.status];
            const open = isOpenMission(mission.status);
            return (
              <li key={mission.id} data-status={mission.status}>
                <div className="decision-head">
                  <strong>{mission.chat_title}</strong>
                  <span className="state-badge" data-status={status.tone}>
                    {t(status.label)}
                  </span>
                </div>
                <p className="mission-goal">{mission.goal}</p>
                <small>
                  {t("AI messages {sent}/{max}", {
                    sent: mission.messages_sent,
                    max: mission.max_messages,
                  })}
                  {" · "}
                  {t("started {time}", { time: time(mission.started_ms) })}
                  {" · "}
                  {open
                    ? t("ends {time}", { time: time(mission.expires_ms) })
                    : mission.finished_ms
                      ? t("ended {time}", { time: time(mission.finished_ms) })
                      : ""}
                </small>
                {mission.status === "paused" && mission.question && (
                  <p className="mission-question">
                    <b>{t("Question")}:</b> {mission.question}
                    <br />
                    <span className="field-hint">
                      {t("Answer the person yourself in Telegram, then resume the task.")}
                    </span>
                  </p>
                )}
                {mission.summary && (
                  <p className="mission-summary">
                    <b>{t("Result")}:</b> {mission.summary}
                  </p>
                )}
                {mission.steps.length > 0 && (
                  <details>
                    <summary>{t("Progress ({count})", { count: mission.steps.length })}</summary>
                    <ol className="mission-steps">
                      {[...mission.steps].reverse().map((step, index) => (
                        <li key={`${step.at_ms}-${index}`} data-kind={step.kind}>
                          <small>
                            {new Date(step.at_ms).toLocaleTimeString(locale)} · {t(STEP_LABEL[step.kind])}
                            {step.detail ? ` · ${tx(step.detail)}` : ""}
                          </small>
                          {step.text && <p>{step.text}</p>}
                        </li>
                      ))}
                    </ol>
                  </details>
                )}
                <div className="task-actions">
                  {mission.status === "paused" && (
                    <Button variant="link" onClick={() => act(() => resumeTelegramMission(mission.id), mission.id)}>
                      {t("Resume")}
                    </Button>
                  )}
                  {open ? (
                    <Button
                      variant="link-danger"
                      onClick={() => {
                        if (window.confirm(t("Stop this conversation task?")))
                          act(() => stopTelegramMission(mission.id), mission.id);
                      }}
                    >
                      {t("Stop")}
                    </Button>
                  ) : (
                    <Button
                      variant="link-danger"
                      onClick={() => act(() => deleteTelegramMission(mission.id), mission.id)}
                    >
                      {t("Delete")}
                    </Button>
                  )}
                </div>
              </li>
            );
          })}
        </ol>
      )}
      {message && (
        <p role="alert" className="inline-message warning-text">
          {tx(message)}
        </p>
      )}
    </section>
  );
}
