import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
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
  Square,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import { Button, EmptyState, Field, PageHeader, SectionHeading, Toggle } from "../App";
import { InfoTip } from "./InfoTip";
import { useI18n, type MessageKey } from "../lib/i18n";
import { aiAccessStore, useTelegramAiAccess } from "../lib/aiAccessStore";
import {
  cancelAiRequest,
  completeAiPrompt,
  createAiConnection,
  deleteAiConnection,
  fetchAiModels,
  getAiAnswers,
  getAiPoolUsage,
  getOwnerAbout,
  importOwnerAbout,
  setOwnerAbout,
  setAiAnswers,
  listAiConnections,
  listAiProviderPresets,
  moveAiConnection,
  answerTelegramDecision,
  getTelegramDecisions,
  onTelegramDecision,
  setTelegramDecisionSettings,
  setTelegramAiAccess,
  setTelegramAutoReply,
  testAiConnection,
  updateAiConnection,
  type AiAnswerEntry,
  type AiChatTurn,
  type AiCompletion,
  type AiConnection,
  type AiHealthState,
  type AiPoolUsage,
  type AiPricingTier,
  type AiProviderPreset,
  type AutoReplySettings,
  type DecisionSettings,
  type TelegramDecision,
  type TelegramAiAccess,
} from "../lib/runtime";
import {
  clampConcurrent,
  cooldownSecondsLeft,
  groupPresets,
  healthLabel,
  initialConnectionForm,
  MAX_CONCURRENT,
  MIN_CONCURRENT,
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
      <OwnerAboutPanel />
      <AnswerListPanel />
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
  const [usage, setUsage] = useState<Record<string, AiPoolUsage>>({});
  const [now, setNow] = useState(() => Date.now());

  // Live load and cooldowns (ADR-0036); this call never reads the keyring.
  useEffect(() => {
    if (connections.length === 0) return;
    let active = true;
    const refresh = () => {
      void getAiPoolUsage()
        .then((list) => {
          if (!active) return;
          setUsage(Object.fromEntries(list.map((item) => [item.id, item])));
          setNow(Date.now());
        })
        .catch(() => undefined);
    };
    refresh();
    const timer = window.setInterval(refresh, 3_000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [connections.length]);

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
      <SectionHeading
        eyebrow={t("Working together")}
        title={t("Your AI connections")}
        info={t("All enabled connections work at the same time: each request goes to a free connection, so several people are answered in parallel. A connection that is rate-limited, unreachable or has a rejected key rests for a while, and its request moves to another one. The order only breaks ties.")}
      />
      <ol className="ai-connection-rows">
        {connections.map((connection, index) => {
          const live = usage[connection.id];
          const capacity = live?.max_concurrent ?? connection.max_concurrent;
          const inFlight = live?.busy ?? connection.busy;
          const untilOwner = live?.cooldown_until_owner ?? connection.cooldown_until_owner;
          const restSeconds = cooldownSecondsLeft(live ? live.cooldown_until_ms : connection.cooldown_until_ms, now);
          return (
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
                {connection.retired && (
                  <span className="state-badge" data-status="error" title={connection.retired}>
                    {t("Service shut down")}
                  </span>
                )}
                {connection.health && !connection.retired && (
                  <span
                    className="state-badge"
                    data-status={HEALTH_STATUS[connection.health.state]}
                    title={connection.health.message}
                  >
                    {t(healthLabel(connection.health.state))}
                  </span>
                )}
                {connection.enabled && !connection.retired && (
                  <span
                    className="state-badge"
                    data-status={inFlight > 0 ? "pending" : "disconnected"}
                    title={t("Requests running now / parallel requests allowed")}
                  >
                    {t("{busy}/{capacity} busy", { busy: inFlight, capacity })}
                  </span>
                )}
                {connection.enabled && !connection.retired && untilOwner && (
                  <span className="state-badge" data-status="error">
                    {t("Resting until you edit or test it")}
                  </span>
                )}
                {connection.enabled && !connection.retired && !untilOwner && restSeconds > 0 && (
                  <span className="state-badge" data-status="pending">
                    {t("Resting {seconds} s", { seconds: restSeconds })}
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
                          max_concurrent: connection.max_concurrent,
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
          );
        })}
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
      max_concurrent: clampConcurrent(form.maxConcurrent),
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
        {preset.retired && (
          <p className="notice-inline warning-text">
            <TriangleAlert size={15} aria-hidden="true" />
            {t("The provider has shut this service down. Delete this connection; its stored key is removed with it.")}
          </p>
        )}
        {preset.free_tier_data_use_warning && (
          <p className="notice-inline">
            <TriangleAlert size={15} aria-hidden="true" />
            {t("On the free tier this provider may use your requests to improve its products. Check its terms before sending private messages.")}
          </p>
        )}
        <div className="form-grid two">
          <Field label={t("Connection name")}
          info={t("Your own name for this connection, shown in lists and in the reply log.")}>
            <input
              className="ui-input"
              value={form.label}
              maxLength={64}
              onChange={(event) => setForm({ ...form, label: event.target.value })}
            />
          </Field>
          {preset.requires_api_key || preset.kind === "ollama" ? (
            <Field label={t("API key")}
          info={t("The secret key from the provider's website. It is kept in the system keyring, never in a file, and is not shown again.")}>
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
            <Field label={t("Endpoint URL")}
          info={t("The address of the provider's API. It is filled in for known providers; change it only for your own or a compatible server.")}>
              <input
                className="ui-input mono"
                value={form.endpoint}
                placeholder="https://…/v1"
                onChange={(event) => setForm({ ...form, endpoint: event.target.value })}
              />
            </Field>
          )}
          <Field label={t("Model")}
          info={t("Which AI model of this provider answers. Larger models are usually smarter, but slower and more expensive.")}>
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
          <Field
            label={t("Parallel requests")}
            info={t("How many requests this connection may answer at the same time. Keep 1 for free keys; raise it only for paid keys with higher limits.")}
          >
            <input
              className="ui-input"
              type="number"
              min={MIN_CONCURRENT}
              max={MAX_CONCURRENT}
              step={1}
              value={form.maxConcurrent}
              onChange={(event) => setForm({ ...form, maxConcurrent: clampConcurrent(Number(event.target.value)) })}
            />
          </Field>
        </div>
        <Toggle
          label={t("Use this connection")}
          info={t("Off keeps the connection saved but skips it. When several are on, the next one is tried if one fails.")}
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
      <SectionHeading
        eyebrow={t("Transparency")}
        title={t("AI access to Telegram messages")}
        info={t("When enabled, you choose per chat on the Chats page: off, suggestions only, or automatic replies. AI reads a chat only for that chat's mode: the last 30 messages for suggestions, the last 15 for automatic replies.")}
      />
      <Toggle
        label={t("Allow AI to read messages of chats I choose")}
          info={t("The main switch for Telegram and AI. When it is off, no Telegram text is sent to an AI provider, whatever the chat settings are.")}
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
          info={`${t("Lets WALL-E send AI replies in your name in chats set to Auto. Automation must also be running on the Automation page.")} ${t("If you reply yourself during the wait, AI stays silent. Limits: one reply per chat every 15 seconds, 20 per chat and 60 in total per hour.")} ${t("Every automatic reply appears under the bell at the top of the window. With status notifications on (Settings), you also get a system notification.")}`}
          checked={access.auto_reply.enabled}
          onChange={(enabled) => saveAutoReply({ ...access.auto_reply, enabled })}
        />
        <div className="form-grid two">
          <Field label={t("Wait before replying (seconds)")}
          info={`${t("How long WALL-E waits after the last message before replying (5–600). Each new message restarts the wait, so several messages get one reply.")} ${t("If you read the message in Telegram within this time, no reply is sent. If you read it while the reply is being prepared, the reply is cancelled.")}`}>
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
          label={t("Also reply to everyone in one-to-one chats whose mode you never chose")}
          info={t("New people who write to you get replies too, with no per-chat step. Messages from these chats are sent to your AI provider. Chats you set to Off or Suggest, groups, channels, bots and Telegram's service chats are never answered this way.")}
          checked={access.auto_reply.everyone}
          onChange={(everyone) => saveAutoReply({ ...access.auto_reply, everyone })}
        />
        <Toggle
          label={t("Start automatic replies with \"WALL-E:\" so people know AI wrote them")}
          info={t("Adds \"WALL-E:\" at the start of automatic replies so the other person knows AI wrote them.")}
          checked={access.auto_reply.marker}
          onChange={(marker) => saveAutoReply({ ...access.auto_reply, marker })}
        />
        <CustomPromptField
          value={access.auto_reply.custom_prompt}
          onSave={(custom_prompt) => saveAutoReply({ ...access.auto_reply, custom_prompt })}
        />
      </div>
      <DecisionPanel access={access} onChange={onChange} />
      {error && <p className="inline-message warning-text">{error}</p>}
    </section>
  );
}

const MAX_CUSTOM_PROMPT_CHARS = 2_000;

/** Extra owner instructions for automatic replies (ADR-0030). */
function CustomPromptField({ value, onSave }: { value: string; onSave: (next: string) => void }) {
  const { t } = useI18n();
  const [draft, setDraft] = useState(value);
  const [savedFrom, setSavedFrom] = useState(value);
  if (savedFrom !== value) {
    setSavedFrom(value);
    setDraft(value);
  }
  const dirty = draft.trim() !== value.trim();
  return (
    <div className="custom-prompt">
      <Field label={t("Extra instructions for the AI")}
          info={t("About you and how to reply. The AI cannot open websites or links, so write the facts here (for example what kind of developer you are and which technologies you use). Automatic replies read the last 15 messages and your note about the person, and never give a decisive answer for you (no agreeing, promising or money); these rules cannot be changed here.")}>
        <textarea
          className="ui-input"
          rows={3}
          value={draft}
          maxLength={MAX_CUSTOM_PROMPT_CHARS}
          placeholder={t("For example: write informally and briefly, use \"sen\" with friends, no emoji.")}
          onChange={(event) => setDraft(event.target.value)}
        />
      </Field>
      {dirty && (
        <div className="control-row">
          <Button onClick={() => onSave(draft)}>{t("Save instructions")}</Button>
          <Button variant="ghost" onClick={() => setDraft(value)}>
            {t("Discard changes")}
          </Button>
        </div>
      )}
    </div>
  );
}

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
        <InfoTip text={t("When a conversation needs your own decision (a meeting, money, a promise, sharing someone's details), AI does not answer it. It asks you on up to two Telegram accounts; you reply there, and AI answers the person according to your decision.")} />
      </h3>
      <div className="form-grid two">
        {[0, 1].map((index) => (
          <Field key={index} label={t("Account to notify {number}", { number: index + 1 })}
            info={t("Where WALL-E asks you for decisions: me for your Saved Messages, or the @username or numeric ID of your other account. Answers are accepted only from these accounts.")}
          >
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
      <div className="form-grid two">
        <Field label={t("Message to the person while waiting (empty: stay silent)")}
          info={t("Sent to the person while WALL-E waits for your decision, for example \"I'll get back to you soon\". Leave it empty to send nothing.")}>
          <input
            className="ui-input"
            value={draft.holding_message}
            maxLength={300}
            onChange={(event) => setDraft({ ...draft, holding_message: event.target.value })}
          />
        </Field>
        <Field label={t("Remind me after (minutes, 0 = never)")}
          info={t("If you do not answer a decision within this time, WALL-E reminds you once. 0 means no reminder.")}>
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
      <Field label={t("My own rules (optional)")}
          info={t("Extra rules for when the AI must ask you instead of answering, for example: always ask me about prices.")}>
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
          info={t("When an answer would need a decision from you (agree, promise, set a time), the AI asks you on your notify accounts instead of answering itself.")}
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

const MAX_ABOUT_CHARS = 8_000;

/** The owner's about.md: information about the owner for automatic replies (ADR-0031). */
function OwnerAboutPanel() {
  const { t } = useI18n();
  const [saved, setSaved] = useState("");
  const [draft, setDraft] = useState("");
  const [path, setPath] = useState("");
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  const apply = (about: { text: string; path: string }) => {
    setSaved(about.text);
    setDraft(about.text);
    setPath(about.path);
  };

  useEffect(() => {
    let active = true;
    void getOwnerAbout()
      .then((about) => {
        if (active) apply(about);
      })
      .catch((reason: unknown) => {
        if (active) setStatus(errorText(reason, t("about.md could not be read.")));
      });
    return () => {
      active = false;
    };
  }, [t]);

  const run = (action: () => Promise<{ text: string; path: string } | null>, done: string) => {
    setBusy(true);
    setStatus("");
    void action()
      .then((about) => {
        if (!about) return;
        apply(about);
        setStatus(done);
      })
      .catch((reason: unknown) => setStatus(errorText(reason, t("about.md could not be saved."))))
      .finally(() => setBusy(false));
  };

  const dirty = draft.trim() !== saved;
  const length = draft.trim().length;

  return (
    <section className="panel subpanel owner-about">
      <SectionHeading
        eyebrow="about.md"
        title={t("About me")}
        info={`${t("Write about yourself in Markdown: who you are, what you do, which technologies you use, how people can reach or learn more about you. Automatic replies use it to answer questions about you. The AI cannot open links, so write the facts themselves.")} ${t("You can also edit the file in any text editor; the next automatic reply reads the new text. It is sent to the AI provider with every automatic reply, so do not put passwords or private data in it.")}`}
      />
      <textarea
        className="ui-input owner-about-editor"
        rows={10}
        value={draft}
        maxLength={MAX_ABOUT_CHARS}
        spellCheck={false}
        placeholder={t("# About me\n\nI am a developer. I build desktop apps and automate work for people and companies...")}
        aria-label={t("About me")}
        onChange={(event) => {
          setStatus("");
          setDraft(event.target.value);
        }}
      />
      <small className="field-hint">
        {length} / {MAX_ABOUT_CHARS}
        {path ? ` · ${t("File")}: ${path}` : ""}
      </small>
      <div className="control-row">
        <Button disabled={busy || !dirty} onClick={() => run(() => setOwnerAbout(draft), t("about.md saved."))}>
          {busy ? t("Working…") : t("Save about.md")}
        </Button>
        <Button variant="ghost" disabled={busy} onClick={() => run(importOwnerAbout, t("about.md imported."))}>
          {t("Import .md file")}
        </Button>
        {dirty && (
          <Button variant="ghost" disabled={busy} onClick={() => setDraft(saved)}>
            {t("Discard changes")}
          </Button>
        )}
      </div>
      {status && <p role="status" className="inline-message">{status}</p>}
    </section>
  );
}

const MAX_ANSWER_ENTRIES = 100;
const MAX_QUESTION_CHARS = 300;
const MAX_ANSWER_CHARS = 1_500;

function sameEntries(left: AiAnswerEntry[], right: AiAnswerEntry[]): boolean {
  return (
    left.length === right.length &&
    left.every((entry, index) => entry.question === right[index].question && entry.answer === right[index].answer)
  );
}

/** The owner's answer list: knowledge for automatic replies (ADR-0029). */
function AnswerListPanel() {
  const { t } = useI18n();
  const [saved, setSaved] = useState<AiAnswerEntry[]>([]);
  const [draft, setDraft] = useState<AiAnswerEntry[]>([]);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void getAiAnswers()
      .then((entries) => {
        if (!active) return;
        setSaved(entries);
        setDraft(entries);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const dirty = !sameEntries(saved, draft);
  const incomplete = draft.some((entry) => !entry.question.trim() || !entry.answer.trim());

  const change = (index: number, patch: Partial<AiAnswerEntry>) => {
    setStatus("");
    setDraft((current) => current.map((entry, at) => (at === index ? { ...entry, ...patch } : entry)));
  };

  const save = () => {
    setBusy(true);
    setStatus("");
    void setAiAnswers(draft)
      .then((stored) => {
        setSaved(stored);
        setDraft(stored);
        setStatus(t("Answer list saved."));
      })
      .catch((reason: unknown) => setStatus(errorText(reason, t("The answer list could not be saved."))))
      .finally(() => setBusy(false));
  };

  return (
    <section className="panel subpanel answer-list">
      <SectionHeading
        eyebrow={t("Knowledge")}
        title={t("Answer list")}
        info={t("Questions people often ask you, with your standard answers. Automatic replies use them as facts: the AI recognises a question even when it is worded differently and answers from your text in the chat's language. It does not change who gets automatic replies.")}
      />
      {draft.length === 0 ? (
        <p className="inline-message">{t("No answers yet.")}</p>
      ) : (
        <ol className="answer-list-items">
          {draft.map((entry, index) => (
            <li key={index} className="answer-list-item">
              <span className="answer-list-number">{index + 1}</span>
              <div className="answer-list-fields">
                <input
                  className="ui-input"
                  value={entry.question}
                  maxLength={MAX_QUESTION_CHARS}
                  placeholder={t("Question, e.g. How much does it cost?")}
                  aria-label={t("Question {number}", { number: index + 1 })}
                  onChange={(event) => change(index, { question: event.target.value })}
                />
                <textarea
                  className="ui-input"
                  rows={2}
                  value={entry.answer}
                  maxLength={MAX_ANSWER_CHARS}
                  placeholder={t("Your standard answer")}
                  aria-label={t("Answer {number}", { number: index + 1 })}
                  onChange={(event) => change(index, { answer: event.target.value })}
                />
              </div>
              <button
                className="icon-button"
                aria-label={t("Remove answer {number}", { number: index + 1 })}
                title={t("Remove")}
                onClick={() => {
                  setStatus("");
                  setDraft((current) => current.filter((_, at) => at !== index));
                }}
              >
                <Trash2 size={15} />
              </button>
            </li>
          ))}
        </ol>
      )}
      <div className="control-row">
        <Button
          variant="ghost"
          icon={<Plus size={15} />}
          disabled={draft.length >= MAX_ANSWER_ENTRIES}
          onClick={() => {
            setStatus("");
            setDraft((current) => [...current, { question: "", answer: "" }]);
          }}
        >
          {t("Add answer")}
        </Button>
        <Button disabled={!dirty || incomplete || busy} onClick={save}>
          {busy ? t("Working…") : t("Save answer list")}
        </Button>
        {dirty && (
          <Button variant="ghost" disabled={busy} onClick={() => setDraft(saved)}>
            {t("Discard changes")}
          </Button>
        )}
      </div>
      {incomplete && <p className="inline-message warning-text">{t("Fill in both the question and the answer, or remove the empty item.")}</p>}
      {status && <p role="status" className="inline-message">{status}</p>}
    </section>
  );
}

type PlaygroundTurn = {
  id: number;
  prompt: string;
  result?: AiCompletion;
  error?: string;
};

const COMPOSER_MAX_HEIGHT_PX = 200;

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
  const [turns, setTurns] = useState<PlaygroundTurn[]>([]);
  const [busy, setBusy] = useState(false);
  const nextId = useRef(1);
  const requestId = useRef<string | null>(null);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const enabled = useMemo(() => connections.filter((connection) => connection.enabled), [connections]);
  const canSend = !busy && prompt.trim().length > 0 && (connectionId !== "" || enabled.length > 0);

  // Grow the composer with its text, up to a cap, like a chat input.
  useLayoutEffect(() => {
    const element = composerRef.current;
    if (!element) return;
    element.style.height = "auto";
    element.style.height = `${Math.min(element.scrollHeight, COMPOSER_MAX_HEIGHT_PX)}px`;
  }, [prompt]);

  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "nearest" });
  }, [turns, busy]);

  const send = () => {
    if (!canSend) return;
    const text = prompt.trim();
    // Answered turns only: a failed prompt is not part of the conversation.
    const history: AiChatTurn[] = turns.flatMap((turn) =>
      turn.result
        ? [
            { role: "user" as const, content: turn.prompt },
            { role: "assistant" as const, content: turn.result.text },
          ]
        : [],
    );
    const id = nextId.current++;
    setTurns((current) => [...current, { id, prompt: text }]);
    setPrompt("");
    setBusy(true);
    const update = (patch: Partial<PlaygroundTurn>) =>
      setTurns((current) => current.map((turn) => (turn.id === id ? { ...turn, ...patch } : turn)));
    // Its own ID, so Stop cancels only this request, never an automatic reply.
    const ownId = `playground-${Date.now().toString(36)}-${id}`;
    requestId.current = ownId;
    void completeAiPrompt(text, connectionId || undefined, history, ownId)
      .then((result) => update({ result }))
      .catch((reason: unknown) => update({ error: errorText(reason, t("AI request could not be completed.")) }))
      .finally(() => {
        requestId.current = null;
        setBusy(false);
        onHealthChange();
        composerRef.current?.focus();
      });
  };

  return (
    <section className="panel subpanel playground">
      <div className="panel-heading compact">
        <div>
          <span className="eyebrow">{t("Playground")}</span>
          <h2>{t("Try a prompt")}</h2>
        </div>
        {turns.length > 0 && !busy && (
          <Button variant="ghost" onClick={() => setTurns([])}>
            {t("Clear chat")}
          </Button>
        )}
      </div>
      <div className="form-grid two">
        <Field label={t("Connection")}
          info={t("Which AI connection answers in this test chat. Nothing here is sent to Telegram.")}>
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
      {turns.length > 0 && (
        <div className="playground-thread" aria-live="polite">
          {turns.map((turn) => (
            <div key={turn.id} className="playground-turn">
              <div className="playground-bubble is-user">{turn.prompt}</div>
              {turn.result ? (
                <div className="playground-bubble is-ai">
                  <p>{turn.result.text}</p>
                  <small className="ai-answer-source">
                    {t("Answered by {label} · {model}", {
                      label: turn.result.connection_label,
                      model: turn.result.model,
                    })}
                  </small>
                  {turn.result.skipped.length > 0 && (
                    <small className="ai-skipped">
                      {t("Skipped")}: {turn.result.skipped.map((item) => `${item.label} (${item.reason})`).join("; ")}
                    </small>
                  )}
                </div>
              ) : turn.error ? (
                <div className="playground-bubble is-ai is-error">
                  <p className="warning-text">{turn.error}</p>
                </div>
              ) : (
                <div className="playground-bubble is-ai is-pending" aria-label={t("Working…")}>
                  <span className="typing-dots" aria-hidden="true">
                    <i />
                    <i />
                    <i />
                  </span>
                </div>
              )}
            </div>
          ))}
          <div ref={endRef} />
        </div>
      )}
      <form
        className="playground-composer"
        onSubmit={(event) => {
          event.preventDefault();
          send();
        }}
      >
        <textarea
          ref={composerRef}
          rows={1}
          value={prompt}
          placeholder={t("Write a prompt")}
          aria-label={t("AI playground prompt")}
          onChange={(event) => setPrompt(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              send();
            }
          }}
        />
        {busy ? (
          <button
            type="button"
            className="composer-send is-stop"
            title={t("Cancel request")}
            aria-label={t("Cancel request")}
            onClick={() => {
              if (requestId.current) void cancelAiRequest(requestId.current);
            }}
          >
            <Square size={13} fill="currentColor" />
          </button>
        ) : (
          <button
            type="submit"
            className="composer-send"
            disabled={!canSend}
            title={t("Generate response")}
            aria-label={t("Generate response")}
          >
            <ArrowUp size={17} strokeWidth={2.4} />
          </button>
        )}
      </form>
      <small className="playground-hint">{t("Enter to send, Shift+Enter for a new line. The AI remembers this conversation until you clear it.")}</small>
    </section>
  );
}
