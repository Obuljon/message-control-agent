import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Bot,
  MessageCircleQuestion,
  ExternalLink,
  Eye,
  KeyRound,
  Plus,
  RefreshCw,
  Sparkles,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import { Button, EmptyState, Field, PageHeader, SectionHeading, Toggle } from "../App";
import { useI18n, type MessageKey } from "../lib/i18n";
import { aiAccessStore, useTelegramAiAccess } from "../lib/aiAccessStore";
import {
  cancelAiRequest,
  completeAiPrompt,
  createAiConnection,
  deleteAiConnection,
  fetchAiModels,
  listAiConnections,
  listAiProviderPresets,
  moveAiConnection,
  answerTelegramDecision,
  getTelegramAutoReplyLog,
  getTelegramDecisions,
  onTelegramDecision,
  setTelegramDecisionSettings,
  onTelegramAutoReply,
  setTelegramAiAccess,
  setTelegramAutoReply,
  testAiConnection,
  updateAiConnection,
  type AiCompletion,
  type AiConnection,
  type AiHealthState,
  type AiPricingTier,
  type AiProviderPreset,
  type AutoReplyLogEntry,
  type AutoReplySettings,
  type DecisionSettings,
  type TelegramDecision,
  type TelegramAiAccess,
} from "../lib/runtime";
import {
  groupPresets,
  healthLabel,
  initialConnectionForm,
  mergeDecision,
  type ConnectionForm,
} from "../lib/aiConnections";

type View = { type: "list" } | { type: "add" } | { type: "edit"; id: string };

const PRICING_LABEL: Record<AiPricingTier, MessageKey> = {
  free: "Free tier",
  free_trial: "Free trial",
  paid: "Paid",
  local: "Local",
};

const HEALTH_STATUS: Record<AiHealthState, string> = {
  ready: "connected",
  rate_limited: "pending",
  key_rejected: "error",
  unreachable: "error",
  error: "error",
};

function errorText(error: unknown, fallback: string): string {
  return typeof error === "string" ? error : fallback;
}

export function AiModelsPage() {
  const { t } = useI18n();
  const [view, setView] = useState<View>({ type: "list" });
  const [presets, setPresets] = useState<AiProviderPreset[]>([]);
  const [connections, setConnections] = useState<AiConnection[]>([]);
  const [access, setAccess] = useTelegramAiAccess();
  const [message, setMessage] = useState("");
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    let active = true;
    void Promise.all([listAiProviderPresets(), listAiConnections(), aiAccessStore.load(true)])
      .then(([nextPresets, nextConnections]) => {
        if (!active) return;
        setPresets(nextPresets);
        setConnections(nextConnections);
      })
      .catch(() => {
        if (active) setMessage(t("AI settings are available only inside the desktop shell."));
      })
      .finally(() => {
        if (active) setLoaded(true);
      });
    return () => {
      active = false;
    };
  }, [t]);

  const editing =
    view.type === "edit" ? connections.find((connection) => connection.id === view.id) : undefined;

  if (view.type === "add" || editing) {
    return (
      <ConnectionEditor
        presets={presets}
        connection={editing}
        onDone={(next) => {
          if (next) setConnections(next);
          setView({ type: "list" });
        }}
      />
    );
  }

  return (
    <>
      <PageHeader
        eyebrow={t("AI Models")}
        title={t("AI connections")}
        description={t("Add API keys from any provider, as many as you need. When one key reaches its limit, WALL-E moves on to the next enabled connection in order.")}
        action={
          <Button icon={<Plus size={16} />} onClick={() => setView({ type: "add" })} disabled={!presets.length}>
            {t("Add AI connection")}
          </Button>
        }
      />
      {message && <p className="inline-message warning-text">{message}</p>}
      <ConnectionList
        connections={connections}
        loaded={loaded}
        onChange={setConnections}
        onEdit={(id) => setView({ type: "edit", id })}
        onAdd={() => setView({ type: "add" })}
      />
      <TelegramAiAccessPanel access={access} onChange={setAccess} />
      <PlaygroundPanel connections={connections} onHealthChange={() => void listAiConnections().then(setConnections)} />
    </>
  );
}

function ConnectionList({
  connections,
  loaded,
  onChange,
  onEdit,
  onAdd,
}: {
  connections: AiConnection[];
  loaded: boolean;
  onChange: (next: AiConnection[]) => void;
  onEdit: (id: string) => void;
  onAdd: () => void;
}) {
  const { t } = useI18n();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");

  const run = (id: string, action: () => Promise<AiConnection[]>) => {
    setBusy(id);
    setError("");
    void action()
      .then(onChange)
      .catch((reason: unknown) => setError(errorText(reason, t("The AI connection could not be updated."))))
      .finally(() => setBusy(null));
  };

  if (loaded && connections.length === 0) {
    return (
      <section className="panel">
        <EmptyState
          icon={<KeyRound size={20} />}
          title={t("No AI connections yet")}
          body={t("Add a free key from Groq, Google Gemini, OpenRouter or another provider to start.")}
          action={t("Add AI connection")}
          onAction={onAdd}
        />
      </section>
    );
  }

  return (
    <section className="panel ai-connection-list">
      <SectionHeading eyebrow={t("Fallback order")} title={t("Your AI connections")} />
      <p className="panel-copy">
        {t("Requests use the first enabled connection. If it is rate-limited, unreachable or its key is rejected, the next one is tried.")}
      </p>
      <ol className="ai-connection-rows">
        {connections.map((connection, index) => (
          <li key={connection.id} className="ai-connection-row" data-enabled={connection.enabled}>
            <span className="ai-priority mono">{index + 1}</span>
            <div className="ai-connection-main">
              <strong>{connection.label}</strong>
              <small>
                {connection.provider_name} · <span className="mono">{connection.model}</span>
              </small>
              <div className="ai-connection-badges">
                <span className={`ai-pricing is-${connection.pricing}`}>{t(PRICING_LABEL[connection.pricing])}</span>
                {connection.requires_api_key && !connection.api_key_configured && (
                  <span className="state-badge" data-status="error">{t("Key missing")}</span>
                )}
                {connection.health && (
                  <span
                    className="state-badge"
                    data-status={HEALTH_STATUS[connection.health.state]}
                    title={connection.health.message}
                  >
                    {t(healthLabel(connection.health.state))}
                  </span>
                )}
              </div>
            </div>
            <div className="ai-connection-actions">
              <label className="ai-enable" title={t("Use this connection")}>
                <input
                  type="checkbox"
                  checked={connection.enabled}
                  disabled={busy === connection.id}
                  onChange={(event) =>
                    run(connection.id, () =>
                      updateAiConnection(
                        connection.id,
                        {
                          label: connection.label,
                          preset_id: connection.preset_id,
                          endpoint: connection.endpoint,
                          model: connection.model,
                          enabled: event.target.checked,
                        },
                        "",
                      ),
                    )
                  }
                />
                <span>{t("Enabled")}</span>
              </label>
              <button
                className="icon-button"
                aria-label={t("Move up")}
                title={t("Move up")}
                disabled={index === 0 || busy !== null}
                onClick={() => run(connection.id, () => moveAiConnection(connection.id, true))}
              >
                <ArrowUp size={15} />
              </button>
              <button
                className="icon-button"
                aria-label={t("Move down")}
                title={t("Move down")}
                disabled={index === connections.length - 1 || busy !== null}
                onClick={() => run(connection.id, () => moveAiConnection(connection.id, false))}
              >
                <ArrowDown size={15} />
              </button>
              <Button
                variant="secondary"
                disabled={busy !== null}
                onClick={() => run(connection.id, () => testAiConnection(connection.id))}
              >
                {busy === connection.id ? t("Testing…") : t("Test")}
              </Button>
              <Button variant="ghost" onClick={() => onEdit(connection.id)}>
                {t("Edit")}
              </Button>
            </div>
          </li>
        ))}
      </ol>
      {error && <p className="inline-message warning-text">{error}</p>}
    </section>
  );
}

function ConnectionEditor({
  presets,
  connection,
  onDone,
}: {
  presets: AiProviderPreset[];
  connection?: AiConnection;
  onDone: (next?: AiConnection[]) => void;
}) {
  const { t } = useI18n();
  const [preset, setPreset] = useState<AiProviderPreset | null>(
    () => (connection ? presets.find((item) => item.id === connection.preset_id) ?? null : null),
  );
  const [form, setForm] = useState<ConnectionForm>(() => initialConnectionForm(preset, connection));
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  const choose = (next: AiProviderPreset) => {
    setPreset(next);
    setForm(initialConnectionForm(next));
    setModels([]);
    setStatus("");
  };

  const loadModels = useCallback(() => {
    if (!preset) return;
    setBusy(true);
    setStatus(t("Loading models…"));
    void fetchAiModels(preset.id, form.endpoint, form.apiKey, connection?.id)
      .then((next) => {
        setModels(next);
        setStatus(next.length ? t("{count} models found.", { count: next.length }) : t("The provider returned no models; type the model ID."));
        if (next.length && !next.includes(form.model)) {
          setForm((current) => ({ ...current, model: next[0] }));
        }
      })
      .catch((reason: unknown) => setStatus(errorText(reason, t("Models could not be loaded."))))
      .finally(() => setBusy(false));
  }, [preset, form.endpoint, form.apiKey, form.model, connection?.id, t]);

  const save = () => {
    if (!preset) return;
    setBusy(true);
    setStatus("");
    const input = {
      label: form.label,
      preset_id: preset.id,
      endpoint: form.endpoint,
      model: form.model,
      enabled: form.enabled,
    };
    const request = connection
      ? updateAiConnection(connection.id, input, form.apiKey)
      : createAiConnection(input, form.apiKey);
    void request
      .then((next) => onDone(next))
      .catch((reason: unknown) => {
        setStatus(errorText(reason, t("The AI connection could not be saved.")));
        setBusy(false);
      });
  };

  const remove = () => {
    if (!connection || !window.confirm(t("Delete this AI connection and its stored key?"))) return;
    setBusy(true);
    void deleteAiConnection(connection.id)
      .then((next) => onDone(next))
      .catch((reason: unknown) => {
        setStatus(errorText(reason, t("The AI connection could not be deleted.")));
        setBusy(false);
      });
  };

  const back = (
    <Button variant="ghost" icon={<ArrowLeft size={15} />} onClick={() => onDone()}>
      {t("Back to AI connections")}
    </Button>
  );

  if (!preset) {
    return (
      <>
        <PageHeader
          eyebrow={t("AI Models")}
          title={t("Choose a provider")}
          description={t("Every provider below works through the same OpenAI-compatible interface. Free tiers have daily limits that change over time.")}
          action={back}
        />
        {groupPresets(presets).map((group) => (
          <section key={group.pricing} className="section-block">
            <SectionHeading eyebrow={t(PRICING_LABEL[group.pricing])} title={t(group.title)} />
            <div className="ai-preset-grid">
              {group.presets.map((item) => (
                <button key={item.id} className="ai-preset" onClick={() => choose(item)}>
                  <strong>{item.name}</strong>
                  <small className="mono">{item.base_url || t("Your own endpoint")}</small>
                  {item.free_tier_data_use_warning && (
                    <span className="ai-preset-warning">
                      <Eye size={12} aria-hidden="true" /> {t("Free tier may use your data")}
                    </span>
                  )}
                </button>
              ))}
            </div>
          </section>
        ))}
      </>
    );
  }

  const canSave =
    !busy &&
    form.label.trim() !== "" &&
    form.model.trim() !== "" &&
    (!preset.endpoint_editable || form.endpoint.trim() !== "") &&
    (connection !== undefined || !preset.requires_api_key || form.apiKey.trim() !== "");

  return (
    <>
      <PageHeader
        eyebrow={preset.name}
        title={connection ? t("Edit AI connection") : t("Add AI connection")}
        description={t("The API key is stored only in your operating system's credential vault and is never shown again.")}
        action={back}
      />
      <section className="panel ai-editor">
        {preset.free_tier_data_use_warning && (
          <p className="notice-inline">
            <TriangleAlert size={15} aria-hidden="true" />
            {t("On the free tier this provider may use your requests to improve its products. Check its terms before sending private messages.")}
          </p>
        )}
        <div className="form-grid two">
          <Field label={t("Connection name")}>
            <input
              className="ui-input"
              value={form.label}
              maxLength={64}
              onChange={(event) => setForm({ ...form, label: event.target.value })}
            />
          </Field>
          {preset.requires_api_key || preset.kind === "ollama" ? (
            <Field label={t("API key")}>
              <input
                className="ui-input"
                type="password"
                autoComplete="off"
                value={form.apiKey}
                placeholder={
                  connection?.api_key_configured
                    ? t("Stored in the OS vault (leave blank to keep)")
                    : preset.requires_api_key
                      ? t("Paste your API key")
                      : t("Optional")
                }
                onChange={(event) => setForm({ ...form, apiKey: event.target.value })}
              />
            </Field>
          ) : null}
          {preset.endpoint_editable && (
            <Field label={t("Endpoint URL")}>
              <input
                className="ui-input mono"
                value={form.endpoint}
                placeholder="https://…/v1"
                onChange={(event) => setForm({ ...form, endpoint: event.target.value })}
              />
            </Field>
          )}
          <Field label={t("Model")}>
            <div className="ai-model-row">
              <input
                className="ui-input mono"
                list="ai-model-options"
                value={form.model}
                placeholder={preset.suggested_model || t("Model ID")}
                onChange={(event) => setForm({ ...form, model: event.target.value })}
              />
              <datalist id="ai-model-options">
                {models.map((model) => (
                  <option key={model} value={model} />
                ))}
              </datalist>
              <Button variant="secondary" icon={<RefreshCw size={14} />} disabled={busy} onClick={loadModels}>
                {t("Load models")}
              </Button>
            </div>
          </Field>
        </div>
        <Toggle
          label={t("Use this connection")}
          checked={form.enabled}
          onChange={(enabled) => setForm({ ...form, enabled })}
        />
        {preset.key_url && (
          <a className="ai-key-link" href={preset.key_url} target="_blank" rel="noreferrer">
            <ExternalLink size={13} aria-hidden="true" /> {t("Get an API key from {provider}", { provider: preset.name })}
          </a>
        )}
        <div className="control-row">
          <Button disabled={!canSave} onClick={save}>
            {busy ? t("Saving…") : connection ? t("Save changes") : t("Add AI connection")}
          </Button>
          {!connection && (
            <Button variant="ghost" onClick={() => setPreset(null)}>
              {t("Choose another provider")}
            </Button>
          )}
          {connection && (
            <Button variant="link-danger" icon={<Trash2 size={14} />} disabled={busy} onClick={remove}>
              {t("Delete")}
            </Button>
          )}
        </div>
        {status && <p role="status" className="inline-message">{status}</p>}
      </section>
    </>
  );
}

function TelegramAiAccessPanel({
  access,
  onChange,
}: {
  access: TelegramAiAccess | null;
  onChange: (next: TelegramAiAccess) => void;
}) {
  const { t } = useI18n();
  const [error, setError] = useState("");
  if (!access) return null;
  const saveAutoReply = (settings: AutoReplySettings) => {
    setError("");
    void setTelegramAutoReply(settings)
      .then(onChange)
      .catch((reason: unknown) => setError(errorText(reason, t("The setting could not be saved."))));
  };
  return (
    <section className={`panel ai-telegram-access${access.enabled ? " is-on" : ""}`}>
      <SectionHeading eyebrow={t("Transparency")} title={t("AI access to Telegram messages")} />
      <p className="panel-copy">
        {t("When enabled, you choose per chat on the Chats page: off, suggestions only, or automatic replies. AI reads the last 30 messages of a chat only for that chat's mode.")}
      </p>
      <Toggle
        label={t("Allow AI to read messages of chats I choose")}
        checked={access.enabled}
        onChange={(enabled) => {
          setError("");
          void setTelegramAiAccess(enabled)
            .then(onChange)
            .catch((reason: unknown) => setError(errorText(reason, t("The setting could not be saved."))));
        }}
      />
      <p className="inline-message">
        {t("Chats allowed for AI: {count}", { count: access.chats.length })} ·{" "}
        {t("Automatic replies: {count}", { count: access.auto_chats.length })}
      </p>

      <div className={`ai-auto-reply${access.auto_reply.enabled ? " is-on" : ""}`}>
        <h3>
          <Bot size={16} aria-hidden="true" /> {t("Automatic replies on my behalf")}
        </h3>
        <p className="notice-inline">
          <TriangleAlert size={15} aria-hidden="true" />
          {t("AI will answer people as you, without asking first. It can be wrong. Telegram may limit accounts that send automated messages. Replies go only to one-to-one chats you set to Auto, and only while automation is running (Automation page).")}
        </p>
        <Toggle
          label={t("Reply automatically in chats set to Auto")}
          checked={access.auto_reply.enabled}
          onChange={(enabled) => saveAutoReply({ ...access.auto_reply, enabled })}
        />
        <div className="form-grid two">
          <Field label={t("Wait before replying (seconds)")}>
            <input
              className="ui-input"
              type="number"
              min={5}
              max={600}
              value={access.auto_reply.delay_seconds}
              onChange={(event) => {
                const value = Number(event.target.value);
                if (Number.isFinite(value) && value >= 5 && value <= 600) {
                  saveAutoReply({ ...access.auto_reply, delay_seconds: Math.round(value) });
                }
              }}
            />
          </Field>
        </div>
        <Toggle
          label={t("Start automatic replies with \"WALL-E:\" so people know AI wrote them")}
          checked={access.auto_reply.marker}
          onChange={(marker) => saveAutoReply({ ...access.auto_reply, marker })}
        />
        <p className="inline-message">
          {t("If you reply yourself during the wait, AI stays silent. Limits: one reply per chat every 15 seconds, 20 per chat and 60 in total per hour.")}
        </p>
        <AutoReplyLog />
      </div>
      <DecisionPanel access={access} onChange={onChange} />
      {error && <p className="inline-message warning-text">{error}</p>}
    </section>
  );
}

function AutoReplyLog() {
  const { t, tx, locale } = useI18n();
  const [entries, setEntries] = useState<AutoReplyLogEntry[]>([]);
  useEffect(() => {
    let active = true;
    void getTelegramAutoReplyLog()
      .then((next) => {
        if (active) setEntries(next);
      })
      .catch(() => undefined);
    const unlisten = onTelegramAutoReply((entry) => {
      if (active) setEntries((current) => [entry, ...current].slice(0, 100));
    }).catch(() => undefined);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.());
    };
  }, []);
  if (entries.length === 0) {
    return <p className="empty-copy">{t("No automatic replies yet.")}</p>;
  }
  return (
    <ol className="auto-reply-log">
      {entries.slice(0, 20).map((entry) => (
        <li key={`${entry.at_ms}-${entry.chat_id}`} data-outcome={entry.outcome}>
          <div>
            <strong>{entry.chat_title ?? entry.chat_id}</strong>
            <small>
              {new Date(entry.at_ms).toLocaleString(locale)} · {t(OUTCOME_LABEL[entry.outcome])}
              {entry.connection_label ? ` · ${entry.connection_label}` : ""}
            </small>
          </div>
          {entry.text ? <p>{entry.text}</p> : <p className="muted">{tx(entry.detail)}</p>}
        </li>
      ))}
    </ol>
  );
}

const OUTCOME_LABEL: Record<AutoReplyLogEntry["outcome"], MessageKey> = {
  sent: "Sent",
  asked_owner: "Asked you",
  skipped: "Skipped",
  failed: "Failed",
};

const DECISION_STATUS: Record<TelegramDecision["status"], { label: MessageKey; tone: string }> = {
  open: { label: "Waiting for you", tone: "pending" },
  answered: { label: "Answered", tone: "connected" },
  expired: { label: "Expired", tone: "disconnected" },
  failed: { label: "Failed", tone: "error" },
};

function DecisionPanel({
  access,
  onChange,
}: {
  access: TelegramAiAccess;
  onChange: (next: TelegramAiAccess) => void;
}) {
  const { t, language } = useI18n();
  const [draft, setDraft] = useState<DecisionSettings>(access.decisions);
  const [savedFrom, setSavedFrom] = useState(access.decisions);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  // Pick up changes made elsewhere (another page or a reload).
  if (savedFrom !== access.decisions) {
    setSavedFrom(access.decisions);
    setDraft(access.decisions);
  }
  const targets = [draft.targets[0] ?? "", draft.targets[1] ?? ""];
  const save = (next: DecisionSettings) => {
    setBusy(true);
    setStatus("");
    void setTelegramDecisionSettings({ ...next, language })
      .then((saved) => {
        onChange(saved);
        setStatus(t("Saved."));
      })
      .catch((reason: unknown) => setStatus(errorText(reason, t("The setting could not be saved."))))
      .finally(() => setBusy(false));
  };
  return (
    <div className={`ai-auto-reply ai-decisions${access.decisions.enabled ? " is-on" : ""}`}>
      <h3>
        <MessageCircleQuestion size={16} aria-hidden="true" /> {t("Ask me when a decision is needed")}
      </h3>
      <p className="panel-copy">
        {t("When a conversation needs your own decision (a meeting, money, a promise, sharing someone's details), AI does not answer it. It asks you on up to two Telegram accounts; you reply there, and AI answers the person according to your decision.")}
      </p>
      <div className="form-grid two">
        {[0, 1].map((index) => (
          <Field key={index} label={t("Account to notify {number}", { number: index + 1 })}>
            <input
              className="ui-input mono"
              value={targets[index]}
              placeholder={index === 0 ? "me" : "@username"}
              onChange={(event) => {
                const next = [...targets];
                next[index] = event.target.value;
                setDraft({ ...draft, targets: next });
              }}
            />
          </Field>
        ))}
      </div>
      <small className="field-hint">
        {t("Use me for your Saved Messages, @username or a numeric user ID for your other accounts.")}
      </small>
      <div className="form-grid two">
        <Field label={t("Message to the person while waiting (empty: stay silent)")}>
          <input
            className="ui-input"
            value={draft.holding_message}
            maxLength={300}
            onChange={(event) => setDraft({ ...draft, holding_message: event.target.value })}
          />
        </Field>
        <Field label={t("Remind me after (minutes, 0 = never)")}>
          <input
            className="ui-input"
            type="number"
            min={0}
            max={1440}
            value={draft.reminder_minutes}
            onChange={(event) =>
              setDraft({ ...draft, reminder_minutes: Math.max(0, Math.round(Number(event.target.value) || 0)) })
            }
          />
        </Field>
      </div>
      <Field label={t("My own rules (optional)")}>
        <textarea
          className="ui-input"
          rows={3}
          maxLength={2000}
          value={draft.rules}
          placeholder={t("For example: always ask me about work and prices.")}
          onChange={(event) => setDraft({ ...draft, rules: event.target.value })}
        />
      </Field>
      <Toggle
        label={t("Ask me instead of deciding")}
        checked={draft.enabled}
        onChange={(enabled) => {
          const next = { ...draft, enabled };
          setDraft(next);
          save(next);
        }}
      />
      <div className="control-row">
        <Button disabled={busy} onClick={() => save(draft)}>
          {busy ? t("Saving…") : t("Save changes")}
        </Button>
      </div>
      {status && <p role="status" className="inline-message">{status}</p>}
      <DecisionList />
    </div>
  );
}

function DecisionList() {
  const { t, locale } = useI18n();
  const [decisions, setDecisions] = useState<TelegramDecision[]>([]);
  const [answers, setAnswers] = useState<Record<number, string>>({});
  const [errors, setErrors] = useState<Record<number, string>>({});
  useEffect(() => {
    let active = true;
    void getTelegramDecisions()
      .then((next) => {
        if (active) setDecisions(next);
      })
      .catch(() => undefined);
    const unlisten = onTelegramDecision((decision) => {
      if (active) setDecisions((current) => mergeDecision(current, decision));
    }).catch(() => undefined);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.());
    };
  }, []);
  const answer = (code: number, text: string) => {
    setErrors((current) => ({ ...current, [code]: "" }));
    void answerTelegramDecision(code, text)
      .then((next) => setDecisions((current) => mergeDecision(current, next)))
      .catch((reason: unknown) =>
        setErrors((current) => ({ ...current, [code]: errorText(reason, t("The answer could not be sent.")) })),
      );
  };
  if (decisions.length === 0) {
    return <p className="empty-copy">{t("No decisions yet.")}</p>;
  }
  return (
    <ol className="decision-list">
      {decisions.slice(0, 20).map((decision) => (
        <li key={decision.code} data-status={decision.status}>
          <div className="decision-head">
            <strong>
              #D{decision.code} · {decision.chat_title}
            </strong>
            <span className="state-badge" data-status={DECISION_STATUS[decision.status].tone}>
              {t(DECISION_STATUS[decision.status].label)}
            </span>
          </div>
          <small>{new Date(decision.created_ms).toLocaleString(locale)}</small>
          <p className="decision-quote">“{decision.quote}”</p>
          <p>
            <b>{t("Question")}:</b> {decision.question}
          </p>
          {decision.status === "open" ? (
            <>
              <div className="decision-options">
                {decision.options.map((option) => (
                  <Button key={option} variant="secondary" onClick={() => answer(decision.code, option)}>
                    {option}
                  </Button>
                ))}
              </div>
              <div className="ai-model-row">
                <input
                  className="ui-input"
                  value={answers[decision.code] ?? ""}
                  placeholder={t("Or write your answer")}
                  onChange={(event) => setAnswers({ ...answers, [decision.code]: event.target.value })}
                />
                <Button
                  disabled={!(answers[decision.code] ?? "").trim()}
                  onClick={() => answer(decision.code, answers[decision.code] ?? "")}
                >
                  {t("Answer")}
                </Button>
              </div>
            </>
          ) : (
            <>
              {decision.answer && (
                <p>
                  <b>{t("Your answer")}:</b> {decision.answer}
                </p>
              )}
              {decision.reply_text && <p className="decision-reply">{decision.reply_text}</p>}
              {decision.detail && <p className="warning-text">{decision.detail}</p>}
            </>
          )}
          {errors[decision.code] && <p className="warning-text">{errors[decision.code]}</p>}
        </li>
      ))}
    </ol>
  );
}

function PlaygroundPanel({
  connections,
  onHealthChange,
}: {
  connections: AiConnection[];
  onHealthChange: () => void;
}) {
  const { t } = useI18n();
  const [connectionId, setConnectionId] = useState("");
  const [prompt, setPrompt] = useState("");
  const [result, setResult] = useState<AiCompletion | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const enabled = useMemo(() => connections.filter((connection) => connection.enabled), [connections]);

  const generate = () => {
    setBusy(true);
    setResult(null);
    setError("");
    void completeAiPrompt(prompt, connectionId || undefined)
      .then(setResult)
      .catch((reason: unknown) => setError(errorText(reason, t("AI request could not be completed."))))
      .finally(() => {
        setBusy(false);
        onHealthChange();
      });
  };

  return (
    <section className="panel subpanel playground">
      <div className="panel-heading compact">
        <div>
          <span className="eyebrow">{t("Playground")}</span>
          <h2>{t("Try a prompt")}</h2>
        </div>
      </div>
      <div className="form-grid two">
        <Field label={t("Connection")}>
          <select
            className="ui-input ui-select"
            value={connectionId}
            onChange={(event) => setConnectionId(event.target.value)}
          >
            <option value="">{t("Automatic (fallback order)")}</option>
            {connections.map((connection) => (
              <option key={connection.id} value={connection.id}>
                {connection.label} · {connection.model}
              </option>
            ))}
          </select>
        </Field>
      </div>
      <textarea
        className="ui-input"
        rows={4}
        value={prompt}
        placeholder={t("Write a prompt")}
        aria-label={t("AI playground prompt")}
        onChange={(event) => setPrompt(event.target.value)}
      />
      <div className="control-row">
        <Button
          icon={<Sparkles size={15} />}
          disabled={busy || !prompt.trim() || (!connectionId && enabled.length === 0)}
          onClick={generate}
        >
          {busy ? t("Working…") : t("Generate response")}
        </Button>
        {busy && (
          <Button variant="ghost" onClick={() => void cancelAiRequest()}>
            {t("Cancel request")}
          </Button>
        )}
      </div>
      {result && (
        <div className="response-box">
          <small className="ai-answer-source">
            {t("Answered by {label} · {model}", { label: result.connection_label, model: result.model })}
          </small>
          <p>{result.text}</p>
          {result.skipped.length > 0 && (
            <small className="ai-skipped">
              {t("Skipped")}: {result.skipped.map((item) => `${item.label} (${item.reason})`).join("; ")}
            </small>
          )}
        </div>
      )}
      {error && <p className="inline-message warning-text">{error}</p>}
    </section>
  );
}
