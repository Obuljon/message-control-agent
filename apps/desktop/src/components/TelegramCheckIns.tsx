import { useEffect, useMemo, useState } from "react";
import { ClipboardCheck, Users } from "lucide-react";
import { Button, EmptyState, Field } from "../App";
import { InfoTip } from "./InfoTip";
import { useI18n, type MessageKey } from "../lib/i18n";
import {
  CHECK_IN_LIMITS,
  ROUND_STATUS,
  everyoneButAdmins,
  mergeRound,
  recipientState,
  toggleRecipient,
  type CheckInForm,
  type RecipientState,
} from "../lib/checkIns";
import {
  closeTelegramCheckInRound,
  deleteTelegramCheckInRound,
  getTelegramAccounts,
  getTelegramChats,
  listGroupMembersForCheckIn,
  listTelegramCheckInRounds,
  onTelegramCheckIn,
  remindTelegramCheckInNow,
  type CheckInReadState,
  type CheckInRound,
  type TelegramAccountSummary,
  type TelegramChatMember,
  type TelegramClientChat,
} from "../lib/runtime";

function errorText(reason: unknown, fallback: string): string {
  return typeof reason === "string" && reason.trim() ? reason : fallback;
}

/**
 * Fields of a check-in (ADR-0037) inside the task form: where it goes, who
 * it is for, what the work is, and when to check and remind.
 */
export function CheckInFields({
  form,
  onChange,
}: {
  form: CheckInForm;
  onChange: (form: CheckInForm) => void;
}) {
  const { t, tx } = useI18n();
  const [accounts, setAccounts] = useState<TelegramAccountSummary[]>([]);
  const [chats, setChats] = useState<TelegramClientChat[]>([]);
  const [members, setMembers] = useState<TelegramChatMember[]>([]);
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState("");
  const [loadingMembers, setLoadingMembers] = useState(false);
  const set = (patch: Partial<CheckInForm>) => onChange({ ...form, ...patch });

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
        if (active) setStatus(errorText(reason, t("Telegram accounts could not be loaded.")));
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
        if (active) setChats(list);
      })
      .catch((reason: unknown) => {
        if (active) setStatus(errorText(reason, t("Telegram chats could not be loaded.")));
      });
    return () => {
      active = false;
    };
  }, [form.accountId, t]);

  const groups = useMemo(() => chats.filter((chat) => chat.kind === "group"), [chats]);
  const people = useMemo(() => {
    const query = filter.trim().toLowerCase();
    const source: { user_id: number; name: string; is_bot: boolean; is_admin: boolean }[] =
      form.delivery === "group"
        ? members
        : chats
            .filter((chat) => chat.kind === "direct" && Number(chat.chat_id) > 0)
            .map((chat) => ({ user_id: Number(chat.chat_id), name: chat.title, is_bot: false, is_admin: false }));
    const filtered = query ? source.filter((person) => person.name.toLowerCase().includes(query)) : source;
    // Chosen people stay visible even when filtered out or not loaded.
    const missing = form.recipients
      .filter((recipient) => !filtered.some((person) => person.user_id === recipient.user_id))
      .map((recipient) => ({ ...recipient, is_bot: false, is_admin: false }));
    return [...missing, ...filtered];
  }, [chats, members, filter, form.delivery, form.recipients]);

  const loadMembers = () => {
    if (!form.accountId || !form.groupId) return;
    setLoadingMembers(true);
    setStatus("");
    void listGroupMembersForCheckIn(form.accountId, form.groupId)
      .then((list) => {
        setMembers(list);
        if (list.length === 0) setStatus(t("No members were found."));
      })
      .catch((reason: unknown) => setStatus(errorText(reason, t("Group members could not be loaded."))))
      .finally(() => setLoadingMembers(false));
  };

  const chosen = (userId: number) => form.recipients.some((recipient) => recipient.user_id === userId);
  const full = form.recipients.length >= CHECK_IN_LIMITS.recipients;

  return (
    <div className="mission-fields">
      <div className="form-grid two">
        {accounts.length > 1 && (
          <Field label={t("Telegram account")} info={t("The signed-in Telegram account the check-in is sent from.")}>
            <select
              aria-label={t("Telegram account")}
              className="ui-input ui-select"
              value={form.accountId}
              onChange={(event) =>
                set({ accountId: event.target.value, groupId: "", groupTitle: "", recipients: [] })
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
        <Field
          label={t("Send to")}
          info={t("A group post mentions the chosen members; you must be the group's owner or an administrator. Direct messages go to people you have already written with.")}
        >
          <select
            aria-label={t("Send to")}
            className="ui-input ui-select"
            value={form.delivery}
            onChange={(event) => {
              setMembers([]);
              set({
                delivery: event.target.value as CheckInForm["delivery"],
                groupId: "",
                groupTitle: "",
                recipients: [],
              });
            }}
          >
            <option value="group">{t("A group (post with mentions)")}</option>
            <option value="direct">{t("Each person directly")}</option>
          </select>
        </Field>
        {form.delivery === "group" && (
          <Field label={t("Group")} info={t("Only groups appear here, not channels.")}>
            <div className="ai-model-row">
              <select
                aria-label={t("Group")}
                className="ui-input ui-select"
                value={form.groupId}
                onChange={(event) => {
                  const chat = groups.find((item) => item.chat_id === event.target.value);
                  setMembers([]);
                  set({ groupId: event.target.value, groupTitle: chat?.title ?? "", recipients: [] });
                }}
              >
                <option value="">{t("Choose a group")}</option>
                {form.groupId && !groups.some((chat) => chat.chat_id === form.groupId) && (
                  <option value={form.groupId}>{form.groupTitle || form.groupId}</option>
                )}
                {groups.map((chat) => (
                  <option key={chat.chat_id} value={chat.chat_id}>
                    {chat.title}
                  </option>
                ))}
              </select>
              <Button
                variant="secondary"
                icon={<Users size={14} />}
                disabled={!form.groupId || loadingMembers}
                onClick={loadMembers}
              >
                {loadingMembers ? t("Loading…") : t("Load members")}
              </Button>
            </div>
          </Field>
        )}
        <Field label={t("Find a person")} info={t("Type part of a name to filter the list.")}>
          <input
            aria-label={t("Find a person")}
            className="ui-input"
            value={filter}
            placeholder={t("Name")}
            onChange={(event) => setFilter(event.target.value)}
          />
        </Field>
      </div>
      {status && (
        <p role="alert" className="inline-message warning-text">
          {tx(status)}
        </p>
      )}
      <fieldset className="check-in-people">
        <legend>
          {t("People ({count} chosen)", { count: form.recipients.length })}
          <InfoTip text={t("Only these people are checked and reminded. Up to 50.")} />
        </legend>
        {form.delivery === "group" && members.length > 0 && (
          <div className="control-row">
            <Button variant="secondary" onClick={() => set({ recipients: everyoneButAdmins(members) })}>
              {t("Everyone except the owner, admins and bots")}
            </Button>
            {form.recipients.length > 0 && (
              <Button variant="ghost" onClick={() => set({ recipients: [] })}>
                {t("Clear the choice")}
              </Button>
            )}
          </div>
        )}
        {people.length === 0 ? (
          <p className="muted">
            {form.delivery === "group" ? t("Choose a group and load its members.") : t("No one-to-one chats yet.")}
          </p>
        ) : (
          <ul>
            {people.map((person) => (
              <li key={person.user_id}>
                <label className="check-in-person">
                  <input
                    type="checkbox"
                    checked={chosen(person.user_id)}
                    disabled={person.is_bot || (!chosen(person.user_id) && full)}
                    onChange={() =>
                      set({
                        recipients: toggleRecipient(form.recipients, {
                          user_id: person.user_id,
                          name: person.name,
                        }),
                      })
                    }
                  />
                  <span>{person.name}</span>
                  {person.is_bot && <small className="muted">{t("bot")}</small>}
                  {person.is_admin && <small className="muted">{t("admin")}</small>}
                </label>
              </li>
            ))}
          </ul>
        )}
      </fieldset>
      <Field
        label={t("The work")}
        info={t("What these people must do. Every day the AI writes the message from this description; your Telegram AI access must be on.")}
      >
        <textarea
          aria-label={t("The work")}
          className="ui-input"
          rows={4}
          maxLength={CHECK_IN_LIMITS.goal}
          value={form.goal}
          placeholder={t("For example: send today's sales report by 18:00.")}
          onChange={(event) => set({ goal: event.target.value })}
        />
      </Field>
      <Field
        label={t("Exact message (optional)")}
        info={t("Sent exactly as written instead of an AI-written message. Leave it empty and the AI writes it.")}
      >
        <textarea
          aria-label={t("Exact message (optional)")}
          className="ui-input"
          rows={2}
          maxLength={CHECK_IN_LIMITS.message}
          value={form.message}
          placeholder={t("Leave empty and the AI writes it from the description.")}
          onChange={(event) => set({ message: event.target.value })}
        />
      </Field>
      <div className="form-grid three">
        <Field
          label={t("Check after (minutes)")}
          info={t("When answers are first checked after sending (15–1440). People who have not answered get the first reminder then.")}
        >
          <input
            aria-label={t("Check after (minutes)")}
            className="ui-input"
            type="number"
            min={CHECK_IN_LIMITS.minMinutes}
            max={CHECK_IN_LIMITS.maxMinutes}
            value={form.checkAfterMinutes}
            onChange={(event) => set({ checkAfterMinutes: event.target.value })}
          />
        </Field>
        <Field label={t("Reminders")} info={t("How many reminders people who have not answered get (0–3). Whoever answers is never reminded again.")}>
          <input
            aria-label={t("Reminders")}
            className="ui-input"
            type="number"
            min={0}
            max={CHECK_IN_LIMITS.maxReminders}
            value={form.reminders}
            onChange={(event) => set({ reminders: event.target.value })}
          />
        </Field>
        <Field label={t("Between reminders (minutes)")} info={t("The time between two reminders (15–1440).")}>
          <input
            aria-label={t("Between reminders (minutes)")}
            className="ui-input"
            type="number"
            min={CHECK_IN_LIMITS.minMinutes}
            max={CHECK_IN_LIMITS.maxMinutes}
            value={form.intervalMinutes}
            onChange={(event) => set({ intervalMinutes: event.target.value })}
          />
        </Field>
        <Field
          label={t("What counts as an answer")}
          info={t("Any answer: a reply to the message or (in a group) a message that mentions you; in a direct chat any message. Reply only: only a reply to the message itself.")}
        >
          <select
            aria-label={t("What counts as an answer")}
            className="ui-input ui-select"
            value={form.answerRule}
            onChange={(event) => set({ answerRule: event.target.value as CheckInForm["answerRule"] })}
          >
            <option value="reply_or_message">{t("Any answer")}</option>
            <option value="reply_only">{t("Only a reply to the message")}</option>
          </select>
        </Field>
        <Field
          label={t("Report after (hours)")}
          info={t("The round closes after this many hours (1–24), or earlier when everyone answered, and you get the report. It must end before the next run.")}
        >
          <input
            aria-label={t("Report after (hours)")}
            className="ui-input"
            type="number"
            min={1}
            max={CHECK_IN_LIMITS.maxCloseHours}
            value={form.closeAfterHours}
            onChange={(event) => set({ closeAfterHours: event.target.value })}
          />
        </Field>
      </div>
    </div>
  );
}

const STATE_LABEL: Record<RecipientState, MessageKey> = {
  answered: "Answered",
  waiting: "No answer yet",
  not_delivered: "Not delivered",
};

const STATE_TONE: Record<RecipientState, string> = {
  answered: "connected",
  waiting: "pending",
  not_delivered: "error",
};

const READ_LABEL: Record<CheckInReadState, MessageKey | null> = {
  read: "read",
  not_read: "not read",
  unknown: null,
};

/** Current and recent check-in rounds with each person's state. */
export function CheckInsPanel() {
  const { t, tx, locale } = useI18n();
  const [rounds, setRounds] = useState<CheckInRound[]>([]);
  const [message, setMessage] = useState("");
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void listTelegramCheckInRounds()
      .then((list) => {
        if (active) setRounds(list.reduce<CheckInRound[]>((acc, item) => mergeRound(acc, item), []));
      })
      .catch((reason: unknown) => {
        if (active) setMessage(errorText(reason, t("Check-ins could not be loaded.")));
      })
      .finally(() => {
        if (active) setLoaded(true);
      });
    const unlisten = onTelegramCheckIn((round) => {
      if (active) setRounds((current) => mergeRound(current, round));
    }).catch(() => undefined);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.());
    };
  }, [t]);

  const act = (id: string, run: () => Promise<CheckInRound>) => {
    setBusy(id);
    setMessage("");
    void run()
      .then((next) => setRounds((current) => mergeRound(current, next)))
      .catch((reason: unknown) => setMessage(errorText(reason, t("The action failed."))))
      .finally(() => setBusy(null));
  };
  const remove = (id: string) => {
    if (!window.confirm(t("Delete this result? If it is still open, nothing more is sent and no report is made."))) return;
    setBusy(id);
    setMessage("");
    void deleteTelegramCheckInRound(id)
      .then(() => setRounds((current) => current.filter((round) => round.id !== id)))
      .catch((reason: unknown) => setMessage(errorText(reason, t("The action failed."))))
      .finally(() => setBusy(null));
  };
  const finished = rounds.filter((round) => round.status !== "open");
  const removeFinished = async () => {
    if (finished.length === 0) return;
    if (!window.confirm(t("Delete {count} closed results?", { count: finished.length }))) return;
    setBusy("all");
    setMessage("");
    const gone = new Set<string>();
    for (const round of finished) {
      try {
        await deleteTelegramCheckInRound(round.id);
        gone.add(round.id);
      } catch (reason) {
        setMessage(errorText(reason, t("The action failed.")));
      }
    }
    setRounds((current) => current.filter((round) => !gone.has(round.id)));
    setBusy(null);
  };
  const time = (ms: number) => new Date(ms).toLocaleString(locale);

  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">{t("Check-ins")}</span>
          <h2>
            {t("Assignments and answers")}
            <InfoTip text={t("Each run sends the work, checks who answered, reminds only those who did not and reports to you. Answers are found by rules, not by AI. Rounds are kept for 30 days.")} />
          </h2>
        </div>
        {finished.length > 0 && (
          <Button variant="danger" disabled={busy !== null} onClick={() => void removeFinished()}>
            {t("Delete closed results ({count})", { count: finished.length })}
          </Button>
        )}
      </div>
      {message && (
        <p role="alert" className="inline-message warning-text">
          {tx(message)}
        </p>
      )}
      {rounds.length === 0 ? (
        <EmptyState
          icon={<ClipboardCheck size={22} />}
          title={loaded ? t("No check-ins yet") : t("Loading…")}
          body={t("Create a task with the action “Assignment and reminders”; each run appears here.")}
        />
      ) : (
        <ol className="mission-list">
          {rounds.slice(0, 30).map((round) => {
            const status = ROUND_STATUS[round.status];
            const open = round.status === "open";
            const title = round.delivery.type === "group" ? round.delivery.chat_title : round.task_name;
            return (
              <li key={round.id} data-status={open ? "active" : round.status}>
                <div className="decision-head">
                  <strong>{title}</strong>
                  <span className="state-badge" data-status={status.tone}>
                    {t(status.label)}
                  </span>
                </div>
                <small className="muted">
                  {time(round.started_ms)} ·{" "}
                  {t("{answered} of {total} answered", {
                    answered: round.recipients.filter((r) => r.answered_ms !== null).length,
                    total: round.recipients.length,
                  })}
                  {open && round.next_check_ms !== null
                    ? ` · ${t("next check {time}", { time: time(round.next_check_ms) })}`
                    : ""}
                </small>
                {round.text && <p className="mission-goal">{round.text}</p>}
                {round.error && <p className="inline-message warning-text">{tx(round.error)}</p>}
                <ul className="check-in-results">
                  {round.recipients.map((recipient) => {
                    const state = recipientState(recipient);
                    const read = READ_LABEL[recipient.read];
                    return (
                      <li key={recipient.user_id}>
                        <span className="state-badge" data-status={STATE_TONE[state]}>
                          {t(STATE_LABEL[state])}
                        </span>
                        <strong>{recipient.name}</strong>
                        {read && state === "waiting" && <small className="muted">{t(read)}</small>}
                        {recipient.reminders_sent > 0 && (
                          <small className="muted">
                            {t("reminded {count}×", { count: recipient.reminders_sent })}
                          </small>
                        )}
                        {recipient.answer_text && <p>{recipient.answer_text}</p>}
                        {recipient.error && <small className="muted">{tx(recipient.error)}</small>}
                      </li>
                    );
                  })}
                </ul>
                <div className="control-row">
                  {open && (
                    <>
                      <Button
                        variant="secondary"
                        disabled={busy === round.id}
                        onClick={() => act(round.id, () => remindTelegramCheckInNow(round.id))}
                      >
                        {t("Remind now")}
                      </Button>
                      <Button
                        variant="ghost"
                        disabled={busy === round.id}
                        onClick={() => act(round.id, () => closeTelegramCheckInRound(round.id))}
                      >
                        {t("Close and report")}
                      </Button>
                    </>
                  )}
                  <Button
                    variant="link-danger"
                    disabled={busy === round.id || busy === "all"}
                    onClick={() => remove(round.id)}
                  >
                    {t("Delete")}
                  </Button>
                </div>
              </li>
            );
          })}
        </ol>
      )}
    </section>
  );
}
