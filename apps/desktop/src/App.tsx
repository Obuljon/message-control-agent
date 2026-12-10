import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  ArrowRight,
  Activity,
  Bot,
  Check,
  ChevronDown,
  ChevronLeft,
  CircleHelp,
  Cloud,
  ExternalLink,
  Info,
  EyeOff,
  KeyRound,
  Laptop,
  ListTodo,
  LockKeyhole,
  LogOut,
  MessageSquare,
  Moon,
  Network,
  Pause,
  Play,
  Plus,
  Power,
  RefreshCw,
  Send,
  ShieldCheck,
  Sparkles,
  Sun,
  TriangleAlert,
  WifiOff,
  X,
} from "lucide-react";
import { NAV_ITEMS, type PageId, pageTitle } from "./lib/navigation";
import { statusTone, taskRunTone, type StatusTone } from "./lib/statusTone";
import {
  confirmPending,
  displayMessages,
  mergeIncomingMessages,
  orderMessages,
  type DisplayTelegramMessage,
  type PendingTelegramMessage,
} from "./lib/telegramMessages";
import {
  readSidebarCollapsed,
  writeSidebarCollapsed,
} from "./lib/sidebarPreference";
import { codeSegments } from "./lib/codeTokens";
import {
  fitWithin,
  formatBytes,
  formatDuration,
  mediaPresentation,
  minithumbnailSrc,
  waveformBars,
  type MediaPresentation,
} from "./lib/telegramMedia";
import QRCode from "qrcode";
import {
  authorizationErrorMessage,
  authorizationMethodAction,
  authorizationStateExplanation,
  authorizationStateLabel,
  authorizationView,
  shouldRenderAuthorizationStatusMessage,
  type AuthorizationMethod,
} from "./lib/telegramAuthorization";
import {
  cancelAiRequest,
  cancelTelegramAuthorization,
  createTelegramAccount,
  completeAiPrompt,
  createTask,
  deleteMaxCredential,
  deleteTask,
  disconnectSyntheticTelegram,
  getAiProviderSettings,
  getRuntimeSettings,
  getRuntimeStatus,
  getSyntheticChats,
  getSyntheticMessages,
  getSyntheticTelegramAccounts,
  getTaskHistory,
  getTasks,
  getTelegramAuthorizationStatus,
  getTelegramAccountInfo,
  getTelegramAccounts,
  getTelegramChats,
  getTelegramMessages,
  onTelegramMessages,
  getTelegramStatus,
  logoutTelegramAccount,
  removeAiProviderKey,
  removeTelegramAccount,
  runTaskNow,
  saveAiProviderSettings,
  saveMaxCredential,
  sendSyntheticMessage,
  sendTelegramMessage,
  setAutostart,
  setRuntimeSettings,
  setTaskState,
  startSyntheticTelegramAuthorization,
  startTelegramAuthorization,
  requestTelegramQr,
  submitSyntheticTelegramCode,
  submitSyntheticTelegramPhone,
  submitTelegramCode,
  submitTelegramPassword,
  submitTelegramPhone,
  testAiProviderConnection,
  testMaxConnection,
  updateRuntimeStatus,
  updateTask,
  type AiProviderSettings,
  type AiResponse,
  type MaxAccountStatus,
  type ScheduledTask,
  type SyntheticAuthorizationState,
  type SyntheticAuthorizationStatus,
  type SyntheticChat,
  type SyntheticMessage,
  type SyntheticTelegramAccount,
  type TaskAction,
  type TaskDraft,
  type TaskRun,
  type TaskSchedule,
  type TelegramAuthState,
  type TelegramAuthorizationStatus,
  type TelegramAccountSummary,
  type TelegramAccountInfo,
  type TelegramClientChat,
  type TelegramClientMessage,
  type TelegramStatus,
} from "./lib/runtime";
import {
  fallbackStatus,
  type RuntimeSettings,
  type RuntimeStatus,
} from "./lib/status";

type Theme = "dark" | "light";
type RuntimeCommand =
  | "pause_automation"
  | "resume_automation"
  | "emergency_stop"
  | "reset_emergency_stop";

function App() {
  const [activePage, setActivePage] = useState<PageId>("overview");
  const [theme, setTheme] = useState<Theme>(() =>
    window.localStorage.getItem("walle-theme") === "light" ? "light" : "dark",
  );
  const [sidebarCollapsed, setSidebarCollapsed] = useState(() =>
    readSidebarCollapsed(window.localStorage),
  );
  const [status, setStatus] = useState<RuntimeStatus>(fallbackStatus);
  const [settings, setSettings] = useState<RuntimeSettings>({
    autostart_enabled: false,
    close_to_tray: true,
    notifications_enabled: true,
  });
  const [telegramStatus, setTelegramStatus] = useState<TelegramStatus | null>(
    null,
  );
  const [telegramAccountId, setTelegramAccountId] = useState(
    "telegram-primary",
  );

  useEffect(() => {
    window.localStorage.setItem("walle-theme", theme);
  }, [theme]);
  useEffect(() => {
    writeSidebarCollapsed(window.localStorage, sidebarCollapsed);
  }, [sidebarCollapsed]);
  useEffect(() => {
    let active = true;
    const refreshTelegram = () => {
      void getTelegramStatus()
        .then((next) => {
          if (active) setTelegramStatus(next);
        })
        .catch(() => undefined);
    };
    void getRuntimeStatus()
      .then(setStatus)
      .catch(() => undefined);
    void getRuntimeSettings()
      .then(setSettings)
      .catch(() => undefined);
    refreshTelegram();
    const interval = window.setInterval(refreshTelegram, 1_000);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, []);

  const updateSetting = (next: RuntimeSettings) => {
    setSettings(next);
    const update =
      next.autostart_enabled !== settings.autostart_enabled
        ? setAutostart(next.autostart_enabled)
        : setRuntimeSettings(next);
    void update.then(setSettings).catch(() => setSettings(settings));
  };
  const updateStatus = (command: RuntimeCommand) => {
    void updateRuntimeStatus(command)
      .then(setStatus)
      .catch(() => undefined);
  };
  const refreshTelegramStatus = () => {
    void getTelegramStatus()
      .then(setTelegramStatus)
      .catch(() => undefined);
  };
  const renderPage = () => {
    const controls = { settings, status, updateSetting, updateStatus };
    switch (activePage) {
      case "accounts":
        return (
          <AccountsPage
            telegramStatus={telegramStatus}
            onConnect={(accountId) => {
              setTelegramAccountId(accountId);
              setActivePage("telegram-authorization");
            }}
          />
        );
      case "chats":
        return (
          <ChatsPage
            telegramStatus={telegramStatus}
            onNavigate={setActivePage}
          />
        );
      case "ai-models":
        return <AiModelsPage />;
      case "tasks":
        return <TasksPage />;
      case "automation":
        return <AutomationPage {...controls} />;
      case "workflows":
        return <WorkflowsPage />;
      case "activity":
        return <ActivityPage status={status} />;
      case "settings":
        return <SettingsPage {...controls} theme={theme} setTheme={setTheme} />;
      case "telegram-authorization":
        return (
          <TelegramAuthorizationPage
            status={telegramStatus}
            accountId={telegramAccountId}
            onBack={() => setActivePage("accounts")}
            onStatusChanged={refreshTelegramStatus}
            onOpenChats={() => setActivePage("chats")}
          />
        );
      case "developer-tools":
        return (
          <DeveloperToolsPage
            telegramStatus={telegramStatus}
          />
        );
      default:
        return (
          <OverviewPage
            telegramStatus={telegramStatus}
            onNavigate={setActivePage}
            {...controls}
          />
        );
    }
  };

  return (
    <div
      className={`app-shell ${theme === "light" ? "theme-light" : "theme-dark"}`}
    >
      <aside
        id="workspace-sidebar"
        className={`sidebar${sidebarCollapsed ? " is-collapsed" : ""}`}
      >
        <button
          className="sidebar-toggle"
          aria-controls="workspace-sidebar"
          aria-expanded={!sidebarCollapsed}
          aria-label={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
          title={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
          onClick={() => setSidebarCollapsed((collapsed) => !collapsed)}
        >
          <ChevronLeft size={14} />
        </button>
        <div className="brand-block">
          <div className="brand-mark">W</div>
          <div className="brand-text">
            <p className="brand-name">WALL-E</p>
            <p className="brand-caption">Local automation</p>
          </div>
        </div>
        <nav className="sidebar-nav" aria-label="Primary navigation">
          <p className="nav-label">Workspace</p>
          {NAV_ITEMS.slice(0, 9).map((item) => (
            <NavButton
              key={item.id}
              item={item}
              active={activePage === item.id}
              collapsed={sidebarCollapsed}
              onClick={setActivePage}
            />
          ))}
          <p className="nav-label nav-label-spaced">Tools</p>
          <NavButton
            item={NAV_ITEMS[9]}
            active={activePage === "developer-tools"}
            collapsed={sidebarCollapsed}
            onClick={setActivePage}
          />
        </nav>
        <div className="sidebar-footer">
          <div className="privacy-note" title={sidebarCollapsed ? "Local-first workspace" : undefined}>
            <LockKeyhole size={15} />
            <span className="sidebar-text">Local-first workspace</span>
          </div>
          <p>
            WALL-E is a third-party application. Connections are always
            user-authorized.
          </p>
        </div>
      </aside>
      <div className="app-main">
        <header className={`topbar${activePage === "chats" ? " is-compact" : ""}`}>
          {activePage === "chats" ? (
            <div className="breadcrumb">
              <span>WALL-E</span>
              <span aria-hidden="true">/</span>
              <strong>{pageTitle(activePage)}</strong>
            </div>
          ) : (
            <div className="breadcrumb">
              <span>Workspace</span>
              <ChevronDown size={14} />
              <strong>{pageTitle(activePage)}</strong>
            </div>
          )}
          <div className="topbar-actions">
            <span
              className={`runtime-pill ${status.emergency_stop ? "is-danger" : status.automation_paused ? "is-warning" : "is-ready"}`}
            >
              <span className="status-dot" />{" "}
              {status.emergency_stop
                ? "Emergency stop"
                : status.automation_paused
                  ? "Automation paused"
                  : "Runtime ready"}
            </span>
            <button
              className="icon-button"
              title={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
              aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} theme`}
              onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            >
              {theme === "dark" ? <Sun size={17} /> : <Moon size={17} />}
            </button>
          </div>
        </header>
        <main className={`page-content${activePage === "chats" ? " is-flush" : ""}`}>
          {renderPage()}
        </main>
      </div>
    </div>
  );
}

function NavButton({
  item,
  active,
  collapsed,
  onClick,
}: {
  item: (typeof NAV_ITEMS)[number];
  active: boolean;
  collapsed: boolean;
  onClick: (page: PageId) => void;
}) {
  const Icon = item.icon;
  // Collapsed: the visible label is hidden, so the button carries it as its
  // accessible name and as a CSS tooltip instead of the native title.
  return (
    <button
      className={`nav-button ${active ? "is-active" : ""}`}
      aria-current={active ? "page" : undefined}
      aria-label={collapsed ? item.label : undefined}
      data-tooltip={collapsed ? item.label : undefined}
      title={collapsed ? undefined : item.description}
      onClick={() => onClick(item.id)}
    >
      <Icon size={18} />
      <span className="sidebar-text">{item.label}</span>
    </button>
  );
}

function OverviewPage({
  status,
  settings,
  telegramStatus,
  updateSetting,
  updateStatus,
  onNavigate,
}: {
  status: RuntimeStatus;
  settings: RuntimeSettings;
  telegramStatus: TelegramStatus | null;
  updateSetting: (next: RuntimeSettings) => void;
  updateStatus: (command: RuntimeCommand) => void;
  onNavigate: (page: PageId) => void;
}) {
  return (
    <>
      <PageHeader
        eyebrow="Workspace"
        title="Good to see you"
        description="Your local command center for user-approved communication automation."
        action={
          <Button
            icon={<ArrowRight size={16} />}
            onClick={() => onNavigate("tasks")}
          >
            View tasks
          </Button>
        }
      />
      <div className="overview-grid">
        <section className="hero-panel">
          <div className="hero-copy">
            <span className="eyebrow">Runtime overview</span>
            <h2>
              {status.background_active
                ? "Your workspace is active"
                : "Your workspace is waiting"}
            </h2>
            <p>{status.message}</p>
          </div>
          <div className="hero-orbit">
            <div className="orbit-ring" />
            <div className="orbit-core">
              <Sparkles size={25} />
            </div>
          </div>
          <div className="hero-metrics">
            <Metric
              label="Active accounts"
              value={String(status.active_accounts)}
            />
            <Metric
              label="Scheduled tasks"
              value={String(status.active_tasks)}
            />
            <Metric
              label="Runtime mode"
              value={status.mode === "mock_only" ? "Safe mode" : status.mode}
            />
          </div>
        </section>
        <RuntimeCard
          status={status}
          settings={settings}
          updateSetting={updateSetting}
          updateStatus={updateStatus}
        />
      </div>
      <section className="section-block">
        <SectionHeading
          eyebrow="Connections"
          title="Your messengers"
          action={
            <Button
              variant="ghost"
              icon={<ArrowRight size={15} />}
              onClick={() => onNavigate("accounts")}
            >
              Manage accounts
            </Button>
          }
        />
        <div className="connection-summary-grid">
          <ConnectionSummary
            name="Telegram"
            tone="telegram"
            status={
              telegramStatus?.authenticated
                ? "Connected"
                : (telegramStatus?.state?.replaceAll("_", " ") ??
                  "Status unavailable")
            }
            icon={<Send size={19} />}
          />
          <ConnectionSummary
            name="MAX"
            tone="max"
            status="Bot API available"
            icon={<Cloud size={19} />}
          />
          <ConnectionSummary
            name="Other platforms"
            tone="neutral"
            status="Official onboarding required"
            icon={<CircleHelp size={19} />}
          />
        </div>
      </section>
      <section className="section-block">
        <SectionHeading
          eyebrow="Privacy by design"
          title="Built to keep control local"
        />
        <div className="feature-grid">
          <Feature
            icon={<ShieldCheck size={19} />}
            title="Protected by default"
            body="Credentials stay in the native vault and authorization gates remain closed until you choose otherwise."
          />
          <Feature
            icon={<EyeOff size={19} />}
            title="Private by default"
            body="Messenger data stays outside the standalone AI playground unless a future, explicit consent path says otherwise."
          />
          <Feature
            icon={<Laptop size={19} />}
            title="Runs on your desktop"
            body="The Rust runtime owns lifecycle and scheduling without requiring a centralized WALL-E backend."
          />
        </div>
      </section>
    </>
  );
}

function AccountsPage({
  telegramStatus,
  onConnect,
}: {
  telegramStatus: TelegramStatus | null;
  onConnect: (accountId: string) => void;
}) {
  const [accounts, setAccounts] = useState<TelegramAccountSummary[]>([]);
  const [label, setLabel] = useState("");
  const [accountError, setAccountError] = useState("");

  useEffect(() => {
    if (!telegramStatus?.authorization_ready) return;
    void getTelegramAccounts().then(setAccounts).catch(() => setAccounts([]));
  }, [telegramStatus?.authorization_ready]);

  const addAccount = () => {
    const nextLabel = label.trim();
    if (!nextLabel) return;
    setAccountError("");
    void createTelegramAccount(nextLabel)
      .then((account) => {
        setAccounts((current) => [...current, account]);
        setLabel("");
        onConnect(account.account_id);
      })
      .catch((error: unknown) =>
        setAccountError(
          typeof error === "string" ? error : "The account could not be added.",
        ),
      );
  };

  return (
    <>
      <PageHeader
        eyebrow="Accounts"
        title="Connect your services"
        description="Each messenger keeps its own official account model and authorization lifecycle. WALL-E never impersonates a provider."
      />
      <div className="platform-list">
        <TelegramPanel
          status={telegramStatus}
          onConnect={() => onConnect("telegram-primary")}
        />
        <section className="panel platform-panel platform-telegram">
          <div className="panel-heading">
            <div>
              <span className="eyebrow">Telegram accounts</span>
              <h2>Account sessions</h2>
            </div>
            <span className="status-pill">{accounts.length} known</span>
          </div>
          <p className="panel-copy">
            Each account has its own TDLib session and vault key. Add another
            account only when the authorization gate is ready.
          </p>
          <div className="account-list">
            {accounts.map((account) => (
              <div className="account-row" key={account.account_id}>
                <button
                  className="list-item"
                  data-status={account.authenticated ? "connected" : statusTone(account.state)}
                  onClick={() => onConnect(account.account_id)}
                >
                  <span className="list-avatar">T</span>
                  <span>
                    <strong>{account.label}</strong>
                    <small>
                      {account.authenticated ? "Connected" : account.state.replaceAll("_", " ")}
                    </small>
                  </span>
                </button>
                <Button
                  variant="link-danger"
                  onClick={() => {
                    void removeTelegramAccount(account.account_id)
                      .then(() => setAccounts((current) => current.filter((item) => item.account_id !== account.account_id)))
                      .catch((error: unknown) => setAccountError(typeof error === "string" ? error : "The account could not be removed."));
                  }}
                >
                  Remove
                </Button>
              </div>
            ))}
          </div>
          <div className="auth-input-row">
            <input
              className="ui-input"
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder="Label for another account"
              aria-label="New Telegram account label"
            />
            <Button disabled={!label.trim()} onClick={addAccount}>
              Add account
            </Button>
          </div>
          {accountError && <p className="inline-message warning-text">{accountError}</p>}
        </section>
        <MessengerConnectionCard
          name="WhatsApp"
          tone="whatsapp"
          icon={<MessageSquare size={21} />}
          accountType="WhatsApp Business Platform"
          availability="Official onboarding required"
          description="WhatsApp connections use Meta's provider-hosted Business onboarding. Personal WhatsApp accounts are not supported by this build."
          href="https://developers.facebook.com/documentation/business-messaging/whatsapp/overview/"
        />
        <MessengerConnectionCard
          name="Instagram"
          tone="instagram"
          icon={<Sparkles size={21} />}
          accountType="Professional Instagram account"
          availability="Official onboarding required"
          description="Instagram messaging requires an eligible professional account and Meta's official Instagram Login flow. Browser sessions are never imported."
          href="https://developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login"
        />
        <MaxAccountPanel />
        <MessengerConnectionCard
          name="Viber"
          tone="viber"
          icon={<Send size={21} />}
          accountType="Viber Bot"
          availability="Not available in this build"
          description="Viber's official bot API is designed for bot accounts. A native account adapter is not enabled in WALL-E yet."
          href="https://developers.viber.com/docs/api/rest-bot-api/"
        />
      </div>
    </>
  );
}
function ChatsPage({
  telegramStatus,
  onNavigate,
}: {
  telegramStatus: TelegramStatus | null;
  onNavigate: (page: PageId) => void;
}) {
  const [accounts, setAccounts] = useState<TelegramAccountSummary[]>([]);
  const [accountId, setAccountId] = useState("");
  const [chats, setChats] = useState<TelegramClientChat[]>([]);
  const [chatId, setChatId] = useState("");
  const [messages, setMessages] = useState<TelegramClientMessage[]>([]);
  const [pending, setPending] = useState<PendingTelegramMessage[]>([]);
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState("");
  const [replyTo, setReplyTo] = useState<TelegramClientMessage | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  // Suggestions awaiting approval. Nothing produces one today because AI is
  // disabled for Telegram; the panel renders only when a suggestion exists.
  const [aiSuggestion, setAiSuggestion] = useState<string | null>(null);

  useEffect(() => {
    if (!telegramStatus?.authorization_ready) {
      return;
    }
    void getTelegramAccounts()
      .then((next) => {
        const connected = next.filter((account) => account.authenticated);
        setAccounts(connected);
        setAccountId((current) =>
          connected.some((account) => account.account_id === current)
            ? current
            : (connected[0]?.account_id ?? ""),
        );
      })
      .catch(() => setError("Telegram accounts could not be loaded."));
  }, [telegramStatus?.authorization_ready]);

  useEffect(() => {
    if (!accountId) return;
    void Promise.resolve()
      .then(() => {
        setLoading(true);
        setError("");
        return getTelegramChats(accountId, query);
      })
      .then((next) => {
        setChats(next);
        setChatId((current) =>
          next.some((chat) => chat.chat_id === current)
            ? current
            : (next[0]?.chat_id ?? ""),
        );
      })
      .catch((next: unknown) =>
        setError(typeof next === "string" ? next : "Telegram chats could not be loaded."),
      )
      .finally(() => setLoading(false));
  }, [accountId, query]);

  // Pending copies are dropped as soon as Telegram's own copy arrives.
  const showServerMessages = (next: TelegramClientMessage[]) => {
    setMessages(orderMessages(next));
    setPending((current) => confirmPending(current, next));
  };

  useEffect(() => {
    if (!accountId || !chatId) {
      return;
    }
    let active = true;
    const refresh = () => {
      void getTelegramMessages(accountId, chatId)
        .then((next) => {
          if (active) showServerMessages(next);
        })
        .catch((next: unknown) => {
          if (active) {
            setError(typeof next === "string" ? next : "Messages could not be loaded.");
          }
        });
    };
    refresh();
    // Live messages arrive as events; this slower poll is only a fallback
    // that also picks up anything an event missed.
    const interval = window.setInterval(refresh, 10_000);
    const unlisten = onTelegramMessages((event) => {
      if (active && event.account_id === accountId) {
        setMessages((current) => mergeIncomingMessages(current, event.messages, chatId));
        setPending((current) => confirmPending(current, event.messages));
      }
    }).catch(() => undefined);
    return () => {
      active = false;
      window.clearInterval(interval);
      void unlisten.then((stop) => stop?.());
    };
  }, [accountId, chatId]);

  const shownMessages = displayMessages(messages, pending, chatId);

  // Stick to the newest message while the reader is at the bottom; leave the
  // position alone once they scroll up to read history.
  const messageListRef = useRef<HTMLDivElement>(null);
  const pinnedToBottom = useRef(true);
  useEffect(() => {
    pinnedToBottom.current = true;
  }, [chatId]);
  useLayoutEffect(() => {
    const list = messageListRef.current;
    if (list && pinnedToBottom.current) list.scrollTop = list.scrollHeight;
  });
  const trackPinned = () => {
    const list = messageListRef.current;
    if (list) {
      pinnedToBottom.current = list.scrollHeight - list.clientHeight - list.scrollTop < 40;
    }
  };

  const selectedChat = chats.find((chat) => chat.chat_id === chatId) ?? null;
  const send = () => {
    const body = draft.trim();
    if (!accountId || !chatId || !body) return;
    // Show the message at once; Telegram's echo (live event or history
    // refresh) replaces it. A failed send stays visible as "Not sent".
    const localId = `local-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    setPending((current) => [
      ...current,
      { local_id: localId, chat_id: chatId, text: body, sent_at_ms: Date.now(), state: "sending" },
    ]);
    setDraft("");
    setReplyTo(null);
    setLoading(true);
    setError("");
    void sendTelegramMessage(accountId, chatId, body, replyTo?.message_id)
      .then(() => getTelegramMessages(accountId, chatId))
      .then(showServerMessages)
      .catch((next: unknown) => {
        setPending((current) =>
          current.map((item) =>
            item.local_id === localId && item.state === "sending"
              ? { ...item, state: "failed" }
              : item,
          ),
        );
        setError(typeof next === "string" ? next : "Telegram message was not sent.");
      })
      .finally(() => setLoading(false));
  };
  const dismissPending = (localId: string) =>
    setPending((current) => current.filter((item) => item.local_id !== localId));

  return (
    <div className="chats-screen">
      {!telegramStatus?.authorization_ready && (
        <div className="chats-notices">
          <div className="notice-banner">
            <ShieldCheck size={18} />
            <span>
              {telegramStatus?.authorization_blocked_reason ??
                "Telegram client readiness is unavailable."}{" "}
              <button className="link-button" onClick={() => onNavigate("accounts")}>
                Open Accounts
              </button>
            </span>
          </div>
        </div>
      )}
      {error && (
        <div className="chats-notices">
          <div className="notice-banner danger">
            <TriangleAlert size={18} />
            <span>
              <TechnicalText text={error} />
            </span>
          </div>
        </div>
      )}
      {telegramStatus?.authorization_ready && accounts.length === 0 && !error && (
        <div className="chats-notices">
          <EmptyState
            icon={<MessageSquare size={24} />}
            title="No authorized Telegram accounts"
            body="Connect an account in Accounts before opening its chats. Synthetic fixtures are available only in Developer Tools."
            action="Open Accounts"
            onAction={() => onNavigate("accounts")}
          />
        </div>
      )}
      {telegramStatus?.authorization_ready && accounts.length > 0 && (
        <div className="chat-layout">
          <section className="chat-list-pane" aria-label="Telegram chats">
            <div className="account-strip" role="tablist" aria-label="Telegram accounts">
              {accounts.map((account) => (
                <button
                  role="tab"
                  aria-selected={account.account_id === accountId}
                  aria-label={`${account.label} · Telegram · connected`}
                  title={account.label}
                  className={`account-avatar${account.account_id === accountId ? " is-selected" : ""}`}
                  key={account.account_id}
                  onClick={() => setAccountId(account.account_id)}
                >
                  {account.label.slice(0, 1).toUpperCase()}
                </button>
              ))}
              <button
                className="account-avatar is-add"
                title="Add Telegram account"
                aria-label="Add Telegram account"
                onClick={() => onNavigate("accounts")}
              >
                <Plus size={15} />
              </button>
            </div>
            <div className="chat-search">
              <input
                className="ui-input"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="Search chats"
                aria-label="Search Telegram chats"
              />
            </div>
            <div className="chat-rows">
              {loading && chats.length === 0 && <p className="empty-copy">Loading chats…</p>}
              {!loading && chats.length === 0 && <p className="empty-copy">No chats found.</p>}
              {chats.map((chat) => (
                <button
                  className={`chat-row${chat.chat_id === chatId ? " is-selected" : ""}`}
                  // Chat automation is default-deny and no per-chat policy is
                  // exposed to the UI yet, so every conversation shows "muted".
                  data-status="disconnected"
                  title="Automation off for this chat"
                  key={chat.chat_id}
                  onClick={() => setChatId(chat.chat_id)}
                >
                  <ChatAvatar title={chat.title} kind={chat.kind} />
                  <span className="chat-row-text">
                    <span className="chat-row-top">
                      <strong>{chat.title}</strong>
                      {chat.unread_count > 0 && (
                        <span className="chat-row-unread" aria-label={`${chat.unread_count} unread`}>
                          {chat.unread_count}
                        </span>
                      )}
                    </span>
                    <small>{chatKindLabel(chat.kind)}</small>
                  </span>
                </button>
              ))}
            </div>
          </section>
          <section className="conversation-pane">
            {selectedChat ? (
              <>
                <header className="conversation-header">
                  <ChatAvatar title={selectedChat.title} kind={selectedChat.kind} />
                  <div className="conversation-title">
                    <h3>{selectedChat.title}</h3>
                    <span>
                      {chatKindLabel(selectedChat.kind)}
                      {selectedChat.unread_count > 0
                        ? ` · ${selectedChat.unread_count} unread`
                        : " · live Telegram data"}
                    </span>
                  </div>
                  <button
                    className="icon-button"
                    title={CHATS_ABOUT}
                    aria-label="About this chat workspace"
                  >
                    <Info size={16} />
                  </button>
                </header>
                <div className="message-list" ref={messageListRef} onScroll={trackPinned}>
                  {shownMessages.length === 0 && (
                    <p className="empty-copy">No messages in this chat.</p>
                  )}
                  {shownMessages.map((message) => (
                    <MessageBubble
                      key={message.message_id}
                      message={message}
                      variant={bubbleVariant(message)}
                      onReply={() => setReplyTo(message)}
                      onDismiss={() => dismissPending(message.message_id)}
                    />
                  ))}
                </div>
                {replyTo && (
                  <div className="reply-banner">
                    Replying to <strong>{replyTo.text.slice(0, 80)}</strong>
                    <button className="icon-button" onClick={() => setReplyTo(null)} aria-label="Cancel reply"><X size={14} /></button>
                  </div>
                )}
                {aiSuggestion && (
                  <AiSuggestionPanel
                    suggestion={aiSuggestion}
                    onEdit={() => {
                      setDraft(aiSuggestion);
                      setAiSuggestion(null);
                    }}
                    onReject={() => setAiSuggestion(null)}
                  />
                )}
                <div className="message-compose">
                  <input
                    className="ui-input"
                    value={draft}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" && !event.shiftKey) {
                        event.preventDefault();
                        send();
                      }
                    }}
                    placeholder="Write a Telegram message"
                    aria-label="Telegram message"
                    disabled={loading}
                  />
                  <Button
                    variant="accent-outline"
                    icon={<Sparkles size={15} />}
                    disabled
                    title={AI_TELEGRAM_DISABLED}
                  >
                    Suggest AI reply
                  </Button>
                  <Button onClick={send} disabled={loading || !draft.trim()} icon={<Send size={15} />}>
                    Send
                  </Button>
                </div>
              </>
            ) : (
              <EmptyState icon={<MessageSquare size={24} />} title="Select a chat" body="Choose a Telegram conversation to load its message history." />
            )}
          </section>
        </div>
      )}
    </div>
  );
}

const CHATS_ABOUT =
  "A native Telegram client workspace backed by the authorized TDLib account. WALL-E does not send message content to AI providers.";
const AI_TELEGRAM_DISABLED =
  "AI is disabled for Telegram chats: Telegram data is never sent to an AI provider until platform permission is documented.";

function chatKindLabel(kind: TelegramClientChat["kind"]): string {
  switch (kind) {
    case "direct":
      return "Direct chat";
    case "group":
      return "Group";
    case "channel":
      return "Channel";
    default:
      return "Chat";
  }
}

function ChatAvatar({ title, kind }: { title: string; kind: TelegramClientChat["kind"] }) {
  return (
    <span className={`chat-avatar${kind === "direct" ? " is-round" : " is-squircle"}`} aria-hidden="true">
      {title.slice(0, 1).toUpperCase()}
    </span>
  );
}

type BubbleVariant = "incoming" | "manual" | "ai";

// The IPC message shape does not record who authored an outgoing message, and
// AI is disabled for Telegram, so outgoing messages render as manual. The "ai"
// variant carries the mandatory disclosure label for when origin is exposed.
function bubbleVariant(message: TelegramClientMessage): BubbleVariant {
  return message.outgoing ? "manual" : "incoming";
}

function MessageBubble({
  message,
  variant,
  onReply,
  onDismiss,
}: {
  message: DisplayTelegramMessage;
  variant: BubbleVariant;
  onReply: () => void;
  onDismiss: () => void;
}) {
  const local = message.local_state;
  const presentation = mediaPresentation(message);
  const showText = presentation.type === "none" || presentation.showText;
  return (
    <article
      className={`message-bubble is-${variant}${local ? ` is-${local}` : ""}`}
      aria-busy={local === "sending" ? true : undefined}
    >
      {variant === "ai" && (
        <span className="ai-disclosure">
          <Bot size={12} aria-hidden="true" /> WALL-E AI
        </span>
      )}
      {variant === "incoming" && (
        <small className="message-sender">
          <span className="mono">{message.sender_id}</span>
          {message.kind !== "text" ? ` · ${message.kind}` : ""}
        </small>
      )}
      <MessageMedia presentation={presentation} mediaName={message.media_name} />
      {showText && <p>{message.text}</p>}
      {presentation.type === "none" && message.media_name && <small>{message.media_name}</small>}
      {local === "sending" && <small className="message-local-state">Sending…</small>}
      {local === "failed" && (
        <small className="message-local-state" data-status="error">
          Not sent ·{" "}
          <button className="message-reply" onClick={onDismiss}>
            Dismiss
          </button>
        </small>
      )}
      {!local && (
        <button className="message-reply" onClick={onReply}>
          Reply
        </button>
      )}
    </article>
  );
}

/** Inline media for a chat bubble. Renders only metadata TDLib delivered with
 * the message; nothing here downloads a file. */
function MessageMedia({
  presentation,
  mediaName,
}: {
  presentation: MediaPresentation;
  mediaName: string | null;
}) {
  if (presentation.type === "none") return null;
  if (presentation.type === "placeholder") {
    return <small className="message-media-placeholder">{presentation.label}</small>;
  }
  const { media } = presentation;
  if (presentation.type === "photo") {
    const size = fitWithin(media.width, media.height);
    const src = minithumbnailSrc(media);
    return (
      <figure className="message-photo" style={{ width: size.width, height: size.height }}>
        {src ? (
          <img src={src} alt="Photo preview" draggable={false} />
        ) : (
          <span className="message-photo-empty" aria-hidden="true" />
        )}
        <figcaption>
          Photo
          {media.file?.size_bytes != null ? ` · ${formatBytes(media.file.size_bytes)}` : ""}
        </figcaption>
      </figure>
    );
  }
  const bars = waveformBars(media.waveform);
  const title = presentation.voice
    ? "Voice message"
    : [media.performer, media.title].filter(Boolean).join(" — ") || mediaName || "Audio";
  return (
    <div className="message-audio" role="group" aria-label={title}>
      <button
        className="message-audio-play"
        disabled
        aria-label="Play (media download is not enabled yet)"
        title="Media download is not enabled yet"
      >
        <Play size={14} aria-hidden="true" />
      </button>
      <div className="message-audio-body">
        {presentation.voice && bars.length > 0 ? (
          <span className="message-audio-wave" aria-hidden="true">
            {bars.map((height, index) => (
              <i key={index} style={{ height: `${Math.round(height * 100)}%` }} />
            ))}
          </span>
        ) : (
          <>
            {!presentation.voice && <span className="message-audio-title">{title}</span>}
            <span className="message-audio-track" aria-hidden="true" />
          </>
        )}
        <small className="mono">
          {media.duration_seconds != null ? formatDuration(media.duration_seconds) : "--:--"}
          {media.file?.size_bytes != null ? ` · ${formatBytes(media.file.size_bytes)}` : ""}
        </small>
      </div>
    </div>
  );
}

function AiSuggestionPanel({
  suggestion,
  onEdit,
  onReject,
}: {
  suggestion: string;
  onEdit: () => void;
  onReject: () => void;
}) {
  return (
    <section className="ai-suggestion" aria-label="AI suggested reply awaiting approval">
      <span className="ai-disclosure">
        <Sparkles size={12} aria-hidden="true" /> AI suggested reply
      </span>
      <p>{suggestion}</p>
      <div className="ai-suggestion-actions">
        <Button disabled title={AI_TELEGRAM_DISABLED}>
          Send
        </Button>
        <Button variant="accent-outline" onClick={onEdit}>
          Edit
        </Button>
        <Button variant="ghost" onClick={onReject}>
          Reject
        </Button>
      </div>
    </section>
  );
}

function TelegramAuthorizationPage({
  status,
  accountId,
  onBack,
  onStatusChanged,
  onOpenChats,
}: {
  status: TelegramStatus | null;
  accountId: string;
  onBack: () => void;
  onStatusChanged: () => void;
  onOpenChats: () => void;
}) {
  return (
    <>
      <PageHeader
        eyebrow="Telegram authorization"
        title="Connect Telegram to WALL-E"
        description="Authorize your own Telegram account inside WALL-E. WALL-E is a third-party client; it does not copy sessions from Telegram or another application."
        action={
          <Button
            variant="ghost"
            icon={<ArrowRight size={16} />}
            onClick={onBack}
          >
            Back to accounts
          </Button>
        }
      />
      <TelegramAuthorizationFlow
        status={status}
        accountId={accountId}
        onStatusChanged={onStatusChanged}
        onCancel={onBack}
        onOpenChats={onOpenChats}
      />
    </>
  );
}
function AiModelsPage() {
  return (
    <>
      <PageHeader
        eyebrow="AI Models"
        title="Providers and playground"
        description="Configure a provider explicitly, test the connection, and experiment with text that you enter yourself. Messenger data is excluded."
      />
      <AiProviderPanel />
    </>
  );
}
function TasksPage() {
  return (
    <>
      <PageHeader
        eyebrow="Tasks"
        title="Scheduled automation"
        description="Create reminders, standalone AI requests, and synthetic messenger actions that run inside the existing local runtime."
      />
      <TasksPanel />
    </>
  );
}
function AutomationPage({
  status,
  settings,
  updateSetting,
  updateStatus,
}: {
  status: RuntimeStatus;
  settings: RuntimeSettings;
  updateSetting: (next: RuntimeSettings) => void;
  updateStatus: (command: RuntimeCommand) => void;
}) {
  return (
    <>
      <PageHeader
        eyebrow="Automation"
        title="Runtime controls"
        description="Pause, resume, or stop local automation. Every control is reversible except an in-flight external operation, which is never retried automatically when its outcome is ambiguous."
      />
      <RuntimeCard
        status={status}
        settings={settings}
        updateSetting={updateSetting}
        updateStatus={updateStatus}
      />
      <section className="section-block">
        <SectionHeading
          eyebrow="Operational behavior"
          title="What WALL-E does in the background"
        />
        <div className="feature-grid">
          <Feature
            icon={<RefreshCw size={19} />}
            title="Safe restart recovery"
            body="The existing runtime resumes persisted tasks and marks unfinished work according to its recovery rules."
          />
          <Feature
            icon={<Power size={19} />}
            title="Emergency stop"
            body="The kill switch blocks new automation dispatch and must be explicitly reset before work resumes."
          />
          <Feature
            icon={<WifiOff size={19} />}
            title="No detached work"
            body="Background work is owned by the runtime and follows its cancellation and graceful shutdown path."
          />
        </div>
      </section>
    </>
  );
}
function WorkflowsPage() {
  return (
    <>
      <PageHeader
        eyebrow="Workflows"
        title="Workflow builder"
        description="Compose conditional automations when the workflow editor is ready."
      />
      <EmptyState
        icon={<Network size={24} />}
        title="Workflow editor is not enabled yet"
        body="The current MVP provides persistent Tasks with safe local actions. This page is reserved for conditional workflow composition."
        action="Create a task"
      />
    </>
  );
}
function ActivityPage({ status }: { status: RuntimeStatus }) {
  return (
    <>
      <PageHeader
        eyebrow="Activity"
        title="Runtime activity"
        description="A transparent view of what the local runtime is doing."
      />
      <div className="activity-grid">
        <section className="panel">
          <SectionHeading eyebrow="Current state" title="Runtime health" />
          <div className="health-row">
            <span
              className={`health-indicator ${status.background_active ? "is-ready" : "is-muted"}`}
            />
            <div>
              <strong>
                {status.background_active
                  ? "Background runtime active"
                  : "Background runtime inactive"}
              </strong>
              <p>
                {status.runtime_state.replaceAll("_", " ")} · {status.message}
              </p>
            </div>
          </div>
          <div className="detail-list">
            <Detail
              label="Automation"
              value={status.automation_paused ? "Paused" : "Ready"}
            />
            <Detail
              label="Emergency stop"
              value={status.emergency_stop ? "Enabled" : "Clear"}
            />
            <Detail
              label="Notifications"
              value={status.notifications_enabled ? "Enabled" : "Disabled"}
            />
          </div>
        </section>
        <EmptyState
          icon={<Activity size={24} />}
          title="No activity events yet"
          body="Event history will appear here as the runtime records task and connection activity. The current backend does not fabricate events."
        />
      </div>
    </>
  );
}
function SettingsPage({
  settings,
  updateSetting,
  status,
  updateStatus,
  theme,
  setTheme,
}: {
  settings: RuntimeSettings;
  updateSetting: (next: RuntimeSettings) => void;
  status: RuntimeStatus;
  updateStatus: (command: RuntimeCommand) => void;
  theme: Theme;
  setTheme: (theme: Theme) => void;
}) {
  return (
    <>
      <PageHeader
        eyebrow="Settings"
        title="Workspace preferences"
        description="Control how WALL-E starts, stays available, and presents itself on this device."
      />
      <section className="settings-grid">
        <section className="panel">
          <SectionHeading eyebrow="Appearance" title="Theme" />
          <div className="theme-choice-grid">
            <button
              className={`theme-choice ${theme === "dark" ? "is-selected" : ""}`}
              onClick={() => setTheme("dark")}
            >
              <Moon size={19} />
              <span>Dark</span>
              {theme === "dark" && <Check size={16} />}
            </button>
            <button
              className={`theme-choice ${theme === "light" ? "is-selected" : ""}`}
              onClick={() => setTheme("light")}
            >
              <Sun size={19} />
              <span>Light</span>
              {theme === "light" && <Check size={16} />}
            </button>
          </div>
        </section>
        <section className="panel">
          <SectionHeading eyebrow="Runtime" title="Startup and notifications" />
          <div className="toggle-stack">
            <Toggle
              label="Start with my user session"
              checked={settings.autostart_enabled}
              onChange={(checked) =>
                updateSetting({ ...settings, autostart_enabled: checked })
              }
            />
            <Toggle
              label="Close the window to tray"
              checked={settings.close_to_tray}
              onChange={(checked) =>
                updateSetting({ ...settings, close_to_tray: checked })
              }
            />
            <Toggle
              label="Show status notifications"
              checked={settings.notifications_enabled}
              onChange={(checked) =>
                updateSetting({ ...settings, notifications_enabled: checked })
              }
            />
          </div>
        </section>
      </section>
      <section className="panel danger-panel">
        <SectionHeading eyebrow="Safety" title="Emergency controls" />
        <p className="panel-copy">
          Use the emergency stop when you need to prevent new automation
          dispatch immediately.
        </p>
        <Button
          variant={status.emergency_stop ? "warning" : "danger"}
          icon={
            status.emergency_stop ? <Play size={16} /> : <Power size={16} />
          }
          onClick={() =>
            updateStatus(
              status.emergency_stop ? "reset_emergency_stop" : "emergency_stop",
            )
          }
        >
          {status.emergency_stop ? "Reset emergency stop" : "Emergency stop"}
        </Button>
      </section>
    </>
  );
}
function DeveloperToolsPage({
  telegramStatus,
}: {
  telegramStatus: TelegramStatus | null;
}) {
  return (
    <>
      <PageHeader
        eyebrow="Developer Tools"
        title="Diagnostics and synthetic fixtures"
        description="Technical readiness checks and deterministic test data live here so the normal workspace stays focused."
      />
      <div className="notice-banner warning">
        <TriangleAlert size={18} />
        <span>
          Everything in this section is synthetic or diagnostic. It never
          authorizes a real account by itself.
        </span>
      </div>
      <TelegramDiagnostics status={telegramStatus} />
      <SyntheticTelegramPanel showAuthorization />
    </>
  );
}

function RuntimeCard({
  status,
  settings,
  updateSetting,
  updateStatus,
}: {
  status: RuntimeStatus;
  settings: RuntimeSettings;
  updateSetting: (next: RuntimeSettings) => void;
  updateStatus: (command: RuntimeCommand) => void;
}) {
  return (
    <section className="panel runtime-card">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">Always Active runtime</span>
          <h2>
            {status.automation_paused
              ? "Automation is paused"
              : status.emergency_stop
                ? "Automation is stopped"
                : "Automation is ready"}
          </h2>
          <p>
            {status.background_active
              ? "The Rust supervisor is running in the background."
              : "The desktop runtime is not reporting an active supervisor."}
          </p>
        </div>
        <span
          className={`state-badge ${status.emergency_stop ? "danger" : status.automation_paused ? "warning" : "success"}`}
        >
          {status.runtime_state.replaceAll("_", " ")}
        </span>
      </div>
      <div className="control-row">
        <Button
          variant={status.automation_paused ? "primary" : "secondary"}
          icon={
            status.automation_paused ? <Play size={16} /> : <Pause size={16} />
          }
          onClick={() =>
            updateStatus(
              status.automation_paused
                ? "resume_automation"
                : "pause_automation",
            )
          }
        >
          {status.automation_paused ? "Resume automation" : "Pause automation"}
        </Button>
        <Button
          variant={status.emergency_stop ? "warning" : "danger"}
          icon={
            status.emergency_stop ? <Play size={16} /> : <Power size={16} />
          }
          onClick={() =>
            updateStatus(
              status.emergency_stop ? "reset_emergency_stop" : "emergency_stop",
            )
          }
        >
          {status.emergency_stop ? "Reset emergency stop" : "Emergency stop"}
        </Button>
      </div>
      <div className="toggle-grid">
        <Toggle
          label="Start with user session"
          checked={settings.autostart_enabled}
          onChange={(checked) =>
            updateSetting({ ...settings, autostart_enabled: checked })
          }
        />
        <Toggle
          label="Close to tray"
          checked={settings.close_to_tray}
          onChange={(checked) =>
            updateSetting({ ...settings, close_to_tray: checked })
          }
        />
        <Toggle
          label="Status notifications"
          checked={settings.notifications_enabled}
          onChange={(checked) =>
            updateSetting({ ...settings, notifications_enabled: checked })
          }
        />
      </div>
    </section>
  );
}

function TelegramPanel({
  status,
  onConnect,
}: {
  status: TelegramStatus | null;
  onConnect: () => void;
}) {
  return (
    <section className="panel platform-panel platform-telegram">
      <div className="panel-heading">
        <div className="platform-heading">
          <span className="platform-icon telegram">
            <Send size={20} />
          </span>
          <div>
            <span className="eyebrow">Telegram · official TDLib</span>
            <h2>Telegram account</h2>
            <p>
              WALL-E presents TDLib's authorization state without impersonating
              Telegram or importing browser sessions.
            </p>
          </div>
        </div>
        <StateBadge
          value={
            status?.authenticated
              ? "Connected"
              : (status?.state?.replaceAll("_", " ") ?? "Status unavailable")
          }
        />
      </div>
      <div className="telegram-status-grid">
        <Detail
          label="Integration"
          value={status?.integration?.replaceAll("_", " ") ?? "official TDLib"}
        />
        <Detail label="Account" value={status?.account ?? "None connected"} />
        <Detail
          label="Authorization"
          value={status?.authorization?.replaceAll("_", " ") ?? "Disabled"}
        />
        <Detail
          label="Security gate"
          value={status?.security_ready ? "Ready" : "Blocked by default"}
        />
      </div>
      <p className="platform-note">
        <ShieldCheck size={16} />
        {status?.authorization_blocked_reason ??
          "The backend will report when the approved authorization session is ready."}
      </p>
      <div className="control-row secondary-row">
        <Button icon={<Send size={15} />} onClick={onConnect}>
          Connect Telegram
        </Button>
        <a
          className="button secondary"
          href="https://core.telegram.org/tdlib/getting-started"
          target="_blank"
          rel="noreferrer"
        >
          <ExternalLink size={15} /> Read official TDLib authorization guidance
        </a>
      </div>
      <span className="inline-message">
        The authorization experience opens on its own page. Account status comes
        from TDLib.
      </span>
    </section>
  );
}
function TelegramDiagnostics({ status }: { status: TelegramStatus | null }) {
  return (
    <section className="panel diagnostic-panel">
      <SectionHeading eyebrow="Native readiness" title="TDLib diagnostics" />
      <div className="detail-grid">
        <Detail
          label="Build mode"
          value={status?.debug_build ? "debug" : "release"}
        />
        <Detail
          label="Debug opt-in variable"
          value={status?.authorization_opt_in_present ? "present" : "absent"}
        />
        <Detail
          label="Runtime state"
          value={status?.state?.replaceAll("_", " ") ?? "Unavailable"}
          status={statusTone(status?.state ?? "unavailable")}
        />
        <Detail
          label="Supervisor"
          value={status?.supervisor_state?.replaceAll("_", " ") ?? "Unavailable"}
          status={statusTone(status?.supervisor_state ?? "unavailable")}
        />
        <Detail
          label="Last init failure"
          value={status?.last_initialization_failure_category ?? "None"}
          mono
          status={status?.last_initialization_failure_category ? "error" : undefined}
        />
        <Detail
          label="Native transport"
          value={
            status?.native_transport?.replaceAll("_", " ") ?? "Unavailable"
          }
          status={statusTone(status?.native_transport ?? "unavailable")}
        />
        <Detail
          label="Native client"
          value={status?.native_client?.replaceAll("_", " ") ?? "Not checked"}
          status={statusTone(status?.native_client ?? "not checked")}
        />
        <Detail
          label="TDLib version"
          value={status?.tdlib_version ?? "Not verified"}
          mono
        />
        <Detail
          label="Authorization gate"
          value={
            status?.authorization_enabled
              ? "open (debug approval detected)"
              : "closed (explicit approval required)"
          }
          status={status?.authorization_enabled ? "connected" : "disconnected"}
        />
        <Detail
          label="Application config"
          value={status?.application_config?.replaceAll("_", " ") ?? "Unavailable"}
          status={statusTone(status?.application_config ?? "unavailable")}
        />
        <Detail
          label="Credential vault"
          value={
            status?.credential_vault?.replaceAll("_", " ") ?? "Unavailable"
          }
          status={statusTone(status?.credential_vault ?? "unavailable")}
        />
        <Detail
          label="Protected storage"
          value={
            status?.protected_storage?.replaceAll("_", " ") ?? "Unavailable"
          }
          status={statusTone(status?.protected_storage ?? "unavailable")}
        />
      </div>
      <p className="panel-copy">
        {status?.message ??
          "Telegram status is available only inside the desktop shell."}
      </p>
    </section>
  );
}

function TelegramAuthorizationFlow({
  status,
  accountId,
  onStatusChanged,
  onCancel,
  onOpenChats,
}: {
  status: TelegramStatus | null;
  accountId: string;
  onStatusChanged: () => void;
  onCancel: () => void;
  onOpenChats: () => void;
}) {
  const [method, setMethod] = useState<AuthorizationMethod>("qr");
  const [countryCode, setCountryCode] = useState("+998");
  const [phoneNumber, setPhoneNumber] = useState("");
  const [code, setCode] = useState("");
  const [password, setPassword] = useState("");
  const [authorization, setAuthorization] =
    useState<TelegramAuthorizationStatus | null>(null);
  const [accountInfo, setAccountInfo] = useState<TelegramAccountInfo | null>(
    null,
  );
  const [accountInfoFor, setAccountInfoFor] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState(false);
  const [cancelled, setCancelled] = useState(false);
  const [statusRetry, setStatusRetry] = useState(0);

  const account = accountId.trim();
  useEffect(() => {
    if (!status?.authorization_ready || !account) return;
    let active = true;
    const refresh = () => {
      void getTelegramAuthorizationStatus(account)
        .then((next) => {
          if (active) {
            setAuthorization(next);
            setError(false);
          }
        })
        .catch((next: unknown) => {
          if (active) {
            setAuthorization(null);
            setError(true);
            setMessage(authorizationErrorMessage(next));
          }
        })
        .finally(() => {
          if (active) setLoading(false);
        });
    };
    refresh();
    const interval = window.setInterval(refresh, 1_000);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [status?.authorization_ready, account, statusRetry]);

  useEffect(() => {
    if (authorization?.state !== "ready" || !account) {
      return;
    }
    let active = true;
    void getTelegramAccountInfo(account)
      .then((next) => {
        if (active) {
          setAccountInfo(next);
          setAccountInfoFor(account);
        }
      })
      .catch((next: unknown) => {
        if (active) {
          setAccountInfo(null);
          setAccountInfoFor(null);
          setError(true);
          setMessage(authorizationErrorMessage(next));
        }
      });
    return () => {
      active = false;
    };
  }, [authorization?.state, account]);

  const visibleAccountInfo = accountInfoFor === account ? accountInfo : null;

  const retryAuthorizationStatus = () => {
    setAuthorization(null);
    setError(false);
    setMessage("");
    setLoading(true);
    setStatusRetry((current) => current + 1);
  };

  const blockedReason =
    status?.authorization_blocked_reason ??
    "WALL-E could not read the Rust runtime readiness status. Open Developer Tools and restart the desktop runtime before trying again.";

  const selectMethod = (nextMethod: AuthorizationMethod) => {
    setMethod(nextMethod);
    if (!status?.authorization_ready) {
      setError(false);
      setMessage(blockedReason);
    }
  };

  const run = (
    operation: () => Promise<TelegramAuthorizationStatus>,
    markCancelled = false,
  ) => {
    setLoading(true);
    setError(false);
    setCancelled(false);
    setMessage("");
    void operation()
      .then((next) => {
        setAuthorization(next);
        setCode("");
        setPassword("");
        setMessage(next.message);
        setCancelled(markCancelled);
        if (next.state === "ready") onStatusChanged();
      })
      .catch((next: unknown) => {
        setError(true);
        setMessage(authorizationErrorMessage(next));
      })
      .finally(() => setLoading(false));
  };

  const state = authorization?.state ?? "closed";
  const view = authorizationView(
    state,
    method,
    status?.authorization_ready ?? false,
    loading,
    cancelled,
    error,
  );
  const fullPhone = `${countryCode}${phoneNumber.replace(/\D/g, "")}`;
  const canSubmitPhone = /^\+\d{7,15}$/.test(fullPhone);

  const start = () => {
    const action = authorizationMethodAction(
      method,
      status?.authorization_ready ?? false,
    );
    if (action === "blocked") {
      setError(false);
      setMessage(blockedReason);
      return;
    }

    run(async () => {
      const next = await startTelegramAuthorization(account);
      if (action === "start_qr" && next.state === "wait_phone_number") {
        return requestTelegramQr(account);
      }
      return next;
    });
  };

  return (
    <section className="authorization-card">
      <div className="authorization-brand">
        <span className="authorization-logo">
          <Send size={26} />
        </span>
        <div>
          <span className="eyebrow">WALL-E · third-party client</span>
          <h2>Authorize Telegram securely</h2>
          <p>
            Your approval happens here in WALL-E. Telegram remains the service
            you are connecting to.
          </p>
        </div>
      </div>
      <div
        className="authorization-methods"
        role="tablist"
        aria-label="Telegram authorization method"
      >
        <button
          role="tab"
          aria-selected={method === "qr"}
          aria-describedby={!status?.authorization_ready ? "telegram-auth-blocked" : undefined}
          className={method === "qr" ? "is-selected" : ""}
          onClick={() => selectMethod("qr")}
        >
          <span className="method-icon">QR</span>
          <span>
            <strong>Scan QR code</strong>
            <small>Recommended</small>
          </span>
        </button>
        <button
          role="tab"
          aria-selected={method === "phone"}
          aria-describedby={!status?.authorization_ready ? "telegram-auth-blocked" : undefined}
          className={method === "phone" ? "is-selected" : ""}
          onClick={() => selectMethod("phone")}
        >
          <span className="method-icon">+1</span>
          <span>
            <strong>Phone number</strong>
            <small>Use a verification code</small>
          </span>
        </button>
      </div>
      <div className="authorization-body">
        {view === "gate_disabled" && (
          <AuthorizationNotice
            id="telegram-auth-blocked"
            title={
              status
                ? "Authorization is unavailable"
                : "Authorization readiness is unavailable"
            }
            body={
              blockedReason
            }
            tone="warning"
          />
        )}
        {view === "loading" && (
          <AuthorizationNotice
            title="Checking Telegram"
            body="Waiting for the current authorization state from the Rust runtime."
            tone="loading"
          />
        )}
        {view === "qr" && (
          <QrAuthorizationView
            state={state}
            qrLink={authorization?.qr_link ?? null}
            busy={loading}
            onStart={start}
            onUsePhone={() => setMethod("phone")}
          />
        )}
        {view === "phone" && (
          <PhoneAuthorizationView
            started={state === "wait_phone_number"}
            countryCode={countryCode}
            setCountryCode={setCountryCode}
            phoneNumber={phoneNumber}
            setPhoneNumber={setPhoneNumber}
            disabled={loading}
            canSubmit={canSubmitPhone}
            onStart={start}
            onSubmit={() => run(() => submitTelegramPhone(account, fullPhone))}
          />
        )}
        {view === "code" && (
          <AuthInput
            label="Telegram authorization code"
            value={code}
            setValue={setCode}
            button="Verify code"
            disabled={loading || !code.trim()}
            onSubmit={() => run(() => submitTelegramCode(account, code))}
          />
        )}
        {view === "password" && (
          <AuthInput
            label="Two-step verification password"
            value={password}
            setValue={setPassword}
            button="Verify password"
            disabled={loading || !password}
            onSubmit={() =>
              run(() => submitTelegramPassword(account, password))
            }
            password
          />
        )}
        {view === "confirmation" && (
          <AuthorizationNotice
            title="Confirm on another device"
            body="TDLib is waiting for approval from a Telegram session that is already signed in. Use the QR/link presented by the approved TDLib client when it is available."
            tone="loading"
          />
        )}
        {view === "additional_verification" && (
          <AuthorizationNotice
            title="Additional verification required"
            body={
              authorization?.message ??
              "Telegram requested an email verification step that this MVP does not collect. No account data was accepted."
            }
            tone="warning"
          />
        )}
        {view === "ready" && (
          <>
            <AuthorizationNotice
              title="Telegram is connected"
              body="TDLib confirmed authorization. WALL-E will not show chats or process messages until the corresponding product permissions are enabled."
              tone="success"
            />
            {visibleAccountInfo && (
              <div className="authorization-account-info" aria-label="Telegram account information">
                <strong>
                  {visibleAccountInfo.first_name} {visibleAccountInfo.last_name ?? ""}
                </strong>
                <span>
                  {visibleAccountInfo.username ? `@${visibleAccountInfo.username}` : "Telegram account"}
                  {visibleAccountInfo.phone_number ? ` · ${visibleAccountInfo.phone_number}` : ""}
                </span>
              </div>
            )}
            <Button icon={<MessageSquare size={15} />} onClick={onOpenChats}>
              Open Chats
            </Button>
          </>
        )}
        {view === "cancelled" && (
          <AuthorizationNotice
            title="Authorization cancelled"
            body="The account-scoped session was closed without logging out. You can return to this flow and resume later."
            tone="neutral"
          />
        )}
        {view === "error" && (
          <>
            <AuthorizationNotice
              title="Authorization could not continue"
              body={
                message ||
                authorization?.message ||
                "The runtime reported a sanitized authorization error."
              }
              tone="danger"
            />
            <Button variant="secondary" onClick={retryAuthorizationStatus} disabled={loading}>
              Retry status
            </Button>
          </>
        )}
        {view === "unsupported" && (
          <AuthorizationNotice
            title="This authorization step is not available"
            body={
              authorization?.message ??
              "TDLib reported a state that this UI does not collect. The flow remains closed rather than guessing."
            }
            tone="warning"
          />
        )}
      </div>
      {authorization?.initialization_stage && (
        <details className="authorization-diagnostics">
          <summary>Initialization diagnostics</summary>
          <div className="detail-grid">
            <Detail label="Stage" value={authorization.initialization_stage} mono />
            <Detail
              label="Correlation"
              value={authorization.initialization_correlation_id ?? "None"}
              mono
            />
            <Detail
              label="TDLib response type"
              value={authorization.initialization_response_type ?? "None"}
              mono
            />
            <Detail
              label="TDLib error code"
              value={
                authorization.initialization_tdlib_error_code === null
                  ? "None"
                  : String(authorization.initialization_tdlib_error_code)
              }
              mono
              emphasis
              status={
                authorization.initialization_tdlib_error_code === null ? undefined : "error"
              }
            />
            <Detail
              label="Error category"
              value={authorization.initialization_error_category ?? "None"}
              mono
              status={authorization.initialization_error_category ? "error" : undefined}
            />
            <Detail
              label="First auth state"
              value={authorization.initialization_first_authorization_state ?? "None"}
              mono
            />
            <Detail
              label="Next auth state"
              value={authorization.initialization_next_authorization_state ?? "None"}
              mono
              emphasis
              status={
                authorization.initialization_next_authorization_state
                  ? statusTone(authorization.initialization_next_authorization_state)
                  : undefined
              }
            />
            <Detail
              label="Elapsed"
              value={
                authorization.initialization_elapsed_ms === null
                  ? "None"
                  : `${authorization.initialization_elapsed_ms} ms`
              }
              mono
            />
            <Detail
              label="Managed client"
              value={authorization.client_registered ? "registered" : "not registered"}
              status={authorization.client_registered ? "connected" : "disconnected"}
            />
            <Detail
              label="Connection"
              value={authorization.connection_state.replaceAll("_", " ")}
              status={statusTone(authorization.connection_state)}
            />
          </div>
        </details>
      )}
      {shouldRenderAuthorizationStatusMessage(view) && (
        <p role="status" className="authorization-message">
          <TechnicalText
            text={
              message ||
              authorization?.message ||
              `${authorizationStateLabel(state)} · ${authorizationStateExplanation(state)}`
            }
          />
          {authorization && ` · connection: ${authorization.connection_state.replaceAll("_", " ")}`}
        </p>
      )}
      <div className="authorization-footer">
        {view !== "ready" && (
          <Button
            variant="ghost"
            onClick={
              state !== "closed" && status?.authorization_ready
                ? () =>
                    run(() => cancelTelegramAuthorization(account), true)
                : onCancel
            }
          >
            <X size={15} /> Cancel
          </Button>
        )}
        {view === "ready" && (
          <Button
            variant="danger"
            disabled={loading}
            onClick={() => run(() => logoutTelegramAccount(account))}
          >
            <LogOut size={15} /> Log out
          </Button>
        )}
        <span>
          <LockKeyhole size={14} /> Secrets are handled by the Rust vault
          boundary.
        </span>
      </div>
    </section>
  );
}

function QrCodeDisplay({ link }: { link: string | null }) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [renderErrorLink, setRenderErrorLink] = useState<string | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !link) return;
    let active = true;
    void QRCode.toCanvas(canvas, link, {
      errorCorrectionLevel: "M",
      margin: 2,
      width: 220,
      color: { dark: "#07111f", light: "#ffffff" },
    }).catch(() => {
      if (active) setRenderErrorLink(link);
    });
    return () => {
      active = false;
    };
  }, [link]);

  if (!link || renderErrorLink === link) {
    return (
      <div className="qr-placeholder" aria-label="Non-scannable QR placeholder">
        <span>QR</span>
        <small>
          Synthetic preview
          <br />
          not scannable
        </small>
      </div>
    );
  }

  return (
    <div className="qr-placeholder qr-live" aria-label="Telegram QR code">
      <canvas ref={canvasRef} />
      <small>Current TDLib link</small>
    </div>
  );
}

function QrAuthorizationView({
  state,
  qrLink,
  busy,
  onStart,
  onUsePhone,
}: {
  state: TelegramAuthState;
  qrLink: string | null;
  busy: boolean;
  onStart: () => void;
  onUsePhone: () => void;
}) {
  return (
    <div className="qr-flow">
      <QrCodeDisplay link={qrLink} />
      <div className="qr-copy">
        <span className="eyebrow">
          {state === "wait_other_device_confirmation"
            ? "Confirmation required"
            : "QR authorization"}
        </span>
        <h3>
          {state === "wait_other_device_confirmation"
            ? "Approve from Telegram"
            : "Use Telegram on your phone"}
        </h3>
        <p>
          {state === "wait_other_device_confirmation"
            ? qrLink
              ? "Scan this current QR code with Telegram on an already authorized device. TDLib refreshes the link frequently."
              : "TDLib is waiting for a verified QR link. The development UI never creates a token locally."
            : "Open Telegram on an already authorized device and scan the QR code supplied by the approved TDLib flow."}
        </p>
        <Button disabled={busy} onClick={onStart}>
          {busy ? "Starting…" : "Start QR authorization"}
        </Button>
        <Button variant="ghost" onClick={onUsePhone}>
          Use phone number instead
        </Button>
      </div>
    </div>
  );
}

function PhoneAuthorizationView({
  started,
  countryCode,
  setCountryCode,
  phoneNumber,
  setPhoneNumber,
  disabled,
  canSubmit,
  onStart,
  onSubmit,
}: {
  started: boolean;
  countryCode: string;
  setCountryCode: (value: string) => void;
  phoneNumber: string;
  setPhoneNumber: (value: string) => void;
  disabled: boolean;
  canSubmit: boolean;
  onStart: () => void;
  onSubmit: () => void;
}) {
  return (
    <div className="phone-flow">
      <span className="eyebrow">Phone authorization</span>
      <h3>Enter your Telegram number</h3>
      <p>
        Use the international format for the account you own. Telegram will
        deliver the next verification step through its official flow.
      </p>
      <div className="phone-input-row">
        <select
          aria-label="Country calling code"
          value={countryCode}
          onChange={(event) => setCountryCode(event.target.value)}
          className="ui-input ui-select"
        >
          <option value="+998">Uzbekistan (+998)</option>
          <option value="+1">United States / Canada (+1)</option>
          <option value="+44">United Kingdom (+44)</option>
          <option value="+49">Germany (+49)</option>
          <option value="+7">Kazakhstan / Russia (+7)</option>
          <option value="+90">Türkiye (+90)</option>
        </select>
        <input
          aria-label="Telegram phone number"
          inputMode="tel"
          value={phoneNumber}
          onChange={(event) => setPhoneNumber(event.target.value)}
          placeholder="90 123 45 67"
          className="ui-input"
        />
      </div>
      <Button
        disabled={disabled || (started ? !canSubmit : false)}
        onClick={started ? onSubmit : onStart}
      >
        {started ? "Continue with phone number" : "Start phone authorization"}
      </Button>
    </div>
  );
}
function AuthInput({
  label,
  value,
  setValue,
  button,
  disabled,
  onSubmit,
  password = false,
}: {
  label: string;
  value: string;
  setValue: (value: string) => void;
  button: string;
  disabled: boolean;
  onSubmit: () => void;
  password?: boolean;
}) {
  return (
    <div className="auth-input-row">
      <input
        aria-label={label}
        type={password ? "password" : "text"}
        autoComplete="off"
        value={value}
        onChange={(event) => setValue(event.target.value)}
        placeholder={label}
        className="ui-input"
      />
      <Button disabled={disabled} onClick={onSubmit}>
        {button}
      </Button>
    </div>
  );
}
function authorizationLabel(state: SyntheticAuthorizationState) {
  return state.replaceAll("_", " ");
}

function MessengerConnectionCard({
  name,
  tone,
  icon,
  accountType,
  availability,
  description,
  href,
}: {
  name: string;
  tone: string;
  icon: ReactNode;
  accountType: string;
  availability: string;
  description: string;
  href: string;
}) {
  return (
    <section className={`panel platform-panel platform-${tone}`}>
      <div className="panel-heading">
        <div className="platform-heading">
          <span className={`platform-icon ${tone}`}>{icon}</span>
          <div>
            <span className="eyebrow">{name}</span>
            <h2>{accountType}</h2>
            <p>{description}</p>
          </div>
        </div>
        <StateBadge value={availability} />
      </div>
      <div className="control-row">
        <a
          className="button secondary"
          href={href}
          target="_blank"
          rel="noreferrer"
        >
          <ExternalLink size={15} /> Open official documentation
        </a>
        <span className="state-inline">
          <WifiOff size={15} /> No live connection is created from this card.
        </span>
      </div>
    </section>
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
      setMessage(
        "Enter an account identifier and token. The token is never shown again.",
      );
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
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string"
            ? error
            : "MAX connection could not be tested.",
        ),
      )
      .finally(() => setBusy(false));
  };
  const remove = () => {
    setBusy(true);
    setMessage("");
    void deleteMaxCredential(accountId.trim())
      .then(setStatus)
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string"
            ? error
            : "MAX credential could not be removed.",
        ),
      )
      .finally(() => setBusy(false));
  };
  return (
    <section className="panel platform-panel platform-max">
      <div className="panel-heading">
        <div className="platform-heading">
          <span className="platform-icon max">
            <Cloud size={20} />
          </span>
          <div>
            <span className="eyebrow">MAX Bot API</span>
            <h2>Bot connection</h2>
            <p>
              Only user-provided bot credentials are accepted. Tokens are
              written directly to the native credential vault.
            </p>
          </div>
        </div>
        <StateBadge
          value={status?.state.replaceAll("_", " ") ?? "Not configured"}
        />
      </div>
      <div className="form-grid three">
        <Field label="Account identifier">
          <input
            aria-label="MAX account identifier"
            value={accountId}
            onChange={(event) => setAccountId(event.target.value)}
            placeholder="max-default"
            className="ui-input"
          />
        </Field>
        <Field label="Bot token">
          <input
            aria-label="MAX bot token"
            type="password"
            value={token}
            onChange={(event) => setToken(event.target.value)}
            placeholder="Never stored in the UI"
            autoComplete="off"
            className="ui-input"
          />
        </Field>
        <div className="field-action">
          <Button disabled={busy} onClick={saveAndTest}>
            {busy ? "Working…" : "Save and test"}
          </Button>
        </div>
      </div>
      <div className="control-row secondary-row">
        <Button variant="ghost" disabled={busy} onClick={remove}>
          <X size={15} /> Remove stored credential
        </Button>
        {message && (
          <span role="status" className="inline-message warning-text">
            {message}
          </span>
        )}
        <a
          className="button secondary"
          href="https://dev.max.ru/docs-api"
          target="_blank"
          rel="noreferrer"
        >
          <ExternalLink size={15} /> MAX Bot API documentation
        </a>
      </div>
    </section>
  );
}

function SyntheticTelegramPanel({
  showAuthorization,
}: {
  showAuthorization: boolean;
}) {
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
  const selectedAccount = accounts.find(
    (account) => account.id === selectedAccountId,
  );
  const selectedAuthorization = selectedAccount?.authorization;
  const visibleChats = selectedAuthorization === "ready" ? chats : [];
  const selectedChat = visibleChats.find((chat) => chat.id === selectedChatId);
  const visibleMessages =
    selectedAuthorization === "ready" && selectedChat ? messages : [];
  const refreshAccounts = () => {
    void getSyntheticTelegramAccounts()
      .then((nextAccounts) => {
        setAccounts(nextAccounts);
        setSelectedAccountId((current) => current || nextAccounts[0]?.id || "");
        setMessage(
          "Synthetic data only. No Telegram account or personal messages are accessed.",
        );
      })
      .catch(() =>
        setMessage(
          "Synthetic workspace is available only inside the desktop shell.",
        ),
      );
  };
  useEffect(refreshAccounts, []);
  useEffect(() => {
    if (!selectedAccountId || selectedAuthorization !== "ready") return;
    void getSyntheticChats(selectedAccountId)
      .then((nextChats) => {
        setChats(nextChats);
        setSelectedChatId((current) =>
          nextChats.some((chat) => chat.id === current)
            ? current
            : nextChats[0]?.id || "",
        );
      })
      .catch(() => setMessage("Synthetic chats could not be loaded."));
  }, [selectedAccountId, selectedAuthorization]);
  useEffect(() => {
    if (
      !selectedAccountId ||
      !selectedChatId ||
      selectedAuthorization !== "ready"
    )
      return;
    void getSyntheticMessages(selectedAccountId, selectedChatId)
      .then(setMessages)
      .catch(() => setMessage("Synthetic messages could not be loaded."));
  }, [selectedAccountId, selectedChatId, selectedAuthorization]);
  const selectAccount = (accountId: string) => {
    setSelectedAccountId(accountId);
    setChats([]);
    setSelectedChatId("");
    setMessages([]);
  };
  const applyAuthorization = (
    operation: () => Promise<SyntheticAuthorizationStatus>,
  ) => {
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
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string"
            ? error
            : "Synthetic authorization could not be updated.",
        ),
      )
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
      .catch(() => setMessage("Synthetic message could not be sent."))
      .finally(() => setBusy(false));
  };
  return (
    <section className="panel synthetic-panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">Mock adapter</span>
          <h2>Local chat workspace</h2>
          <p>
            Deterministic in-memory fixtures for product testing. This panel
            never calls TDLib, a network, or a live account.
          </p>
        </div>
        <StateBadge value="Synthetic only" />
      </div>
      <div className="chat-layout">
        <div className="chat-column account-column">
          <h3>Accounts</h3>
          {accounts.map((account) => (
            <button
              key={account.id}
              className={`list-item ${account.id === selectedAccountId ? "is-selected" : ""}`}
              data-status={statusTone(account.authorization)}
              onClick={() => selectAccount(account.id)}
            >
              <span className="list-avatar">{account.label.slice(0, 1)}</span>
              <span>
                <strong>{account.label}</strong>
                <small>{authorizationLabel(account.authorization)}</small>
              </span>
            </button>
          ))}
          {showAuthorization &&
            selectedAccount &&
            selectedAccount.authorization !== "ready" && (
              <div className="subpanel synthetic-auth">
                <h3>Synthetic authorization</h3>
                <p>
                  Demo values: phone <code>+15550001111</code>, code{" "}
                  <code>12345</code>.
                </p>
                {selectedAccount.authorization === "not_configured" ||
                selectedAccount.authorization === "disconnected" ? (
                  <Button
                    disabled={busy}
                    onClick={() =>
                      applyAuthorization(() =>
                        startSyntheticTelegramAuthorization(selectedAccount.id),
                      )
                    }
                  >
                    Start demo flow
                  </Button>
                ) : selectedAccount.authorization === "waiting_phone_number" ? (
                  <>
                    <input
                      aria-label="Synthetic phone number"
                      value={phone}
                      onChange={(event) => setPhone(event.target.value)}
                      placeholder="Synthetic phone number"
                      className="ui-input"
                    />
                    <Button
                      disabled={busy}
                      onClick={() =>
                        applyAuthorization(() =>
                          submitSyntheticTelegramPhone(
                            selectedAccount.id,
                            phone,
                          ),
                        )
                      }
                    >
                      Submit phone
                    </Button>
                  </>
                ) : (
                  <>
                    <input
                      aria-label="Synthetic authorization code"
                      value={code}
                      onChange={(event) => setCode(event.target.value)}
                      placeholder="Synthetic authorization code"
                      className="ui-input"
                    />
                    <Button
                      disabled={busy}
                      onClick={() =>
                        applyAuthorization(() =>
                          submitSyntheticTelegramCode(selectedAccount.id, code),
                        )
                      }
                    >
                      Submit code
                    </Button>
                  </>
                )}
              </div>
            )}
          {showAuthorization && selectedAccount?.authorization === "ready" && (
            <Button
              variant="danger"
              disabled={busy}
              onClick={() =>
                applyAuthorization(() =>
                  disconnectSyntheticTelegram(selectedAccount.id),
                )
              }
            >
              Disconnect demo account
            </Button>
          )}
        </div>
        <div className="chat-column chat-list-column">
          <h3>Chats</h3>
          {visibleChats.length === 0 ? (
            <EmptyState
              icon={<MessageSquare size={20} />}
              title="No authorized chats"
              body="Authorize a synthetic account in Developer Tools to view fixture chats."
            />
          ) : (
            visibleChats.map((chat) => (
              <button
                key={chat.id}
                onClick={() => setSelectedChatId(chat.id)}
                className={`list-item ${chat.id === selectedChatId ? "is-selected" : ""}`}
              >
                <span className="list-avatar muted">
                  {chat.title.slice(0, 1)}
                </span>
                <span>
                  <strong>{chat.title}</strong>
                  <small>{chat.preview}</small>
                </span>
              </button>
            ))
          )}
        </div>
        <div className="conversation-column">
          <div className="conversation-header">
            <div>
              <h3>{selectedChat?.title ?? "Select a chat"}</h3>
              <span>Mock adapter · synthetic data</span>
            </div>
            <span className="state-badge success">isolated</span>
          </div>
          <div className="message-list">
            {visibleMessages.map((item) => (
              <div
                key={item.id}
                className={`message-bubble ${item.direction === "outbound" ? "outbound" : ""}`}
              >
                <small>{item.sender}</small>
                <p>{item.body}</p>
              </div>
            ))}
            {selectedChat && visibleMessages.length === 0 && (
              <p className="empty-copy">No synthetic messages yet.</p>
            )}
          </div>
          <div className="message-compose">
            <input
              aria-label="Synthetic message"
              disabled={
                !selectedChat ||
                selectedAccount?.authorization !== "ready" ||
                busy
              }
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") sendMessage();
              }}
              placeholder="Write a synthetic message"
              className="ui-input"
            />
            <Button
              disabled={
                !selectedChat ||
                selectedAccount?.authorization !== "ready" ||
                busy ||
                !draft.trim()
              }
              icon={<Send size={15} />}
              onClick={sendMessage}
            >
              Send
            </Button>
          </div>
        </div>
      </div>
      <p role="status" className="inline-message warning-text">
        {message}
      </p>
    </section>
  );
}

function TasksPanel() {
  const [tasks, setTasks] = useState<ScheduledTask[]>([]);
  const [editing, setEditing] = useState<ScheduledTask | null>(null);
  const [name, setName] = useState("Synthetic reminder");
  const [scheduleType, setScheduleType] =
    useState<TaskSchedule["type"]>("one_time");
  const [firstDue, setFirstDue] = useState(defaultTaskDateTime());
  const [intervalSeconds, setIntervalSeconds] = useState("3600");
  const [weekday, setWeekday] = useState("1");
  const [localTime, setLocalTime] = useState("09:00");
  const [actionType, setActionType] =
    useState<TaskAction["type"]>("notification");
  const [title, setTitle] = useState("WALL-E task");
  const [body, setBody] = useState("A scheduled synthetic reminder.");
  const [prompt, setPrompt] = useState(
    "Summarize this scheduled synthetic note.",
  );
  const [accountId, setAccountId] = useState("synthetic-demo");
  const [chatId, setChatId] = useState("synthetic-demo-chat-1");
  const [timezone, setTimezone] = useState(
    () => Intl.DateTimeFormat().resolvedOptions().timeZone || "Asia/Tashkent",
  );
  const [enabled, setEnabled] = useState(true);
  const [message, setMessage] = useState("Loading tasks…");
  const [history, setHistory] = useState<Record<string, TaskRun[]>>({});
  const [busy, setBusy] = useState(false);
  const refresh = () => {
    void getTasks()
      .then((next) => {
        setTasks(next);
        setMessage("Tasks are stored in protected local SQLite storage.");
      })
      .catch(() =>
        setMessage(
          "Task storage is not ready yet; keep the desktop runtime running.",
        ),
      );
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
    if (task.schedule.type === "one_time")
      setFirstDue(task.schedule.at.slice(0, 16));
    if (task.schedule.type === "interval")
      setIntervalSeconds(String(task.schedule.seconds));
    if (task.schedule.type === "weekly")
      setWeekday(String(task.schedule.weekday));
    if (task.schedule.type === "daily" || task.schedule.type === "weekly")
      setLocalTime(
        `${String(task.schedule.hour).padStart(2, "0")}:${String(task.schedule.minute).padStart(2, "0")}`,
      );
    setFirstDue(task.next_due_at?.slice(0, 16) || defaultTaskDateTime());
    setActionType(task.action.type);
    if (task.action.type === "notification") {
      setTitle(task.action.title);
      setBody(task.action.body);
    }
    if (task.action.type === "ai_prompt") setPrompt(task.action.prompt);
    if (task.action.type === "synthetic_messenger") {
      setAccountId(task.action.account_id);
      setChatId(task.action.chat_id);
      setBody(task.action.body);
    }
  };
  const validate = () => {
    if (!name.trim()) return "Add a task name.";
    if (!timezone.trim())
      return "Add an IANA timezone, for example Asia/Tashkent.";
    if (
      scheduleType === "one_time" &&
      Number.isNaN(new Date(firstDue).getTime())
    )
      return "Choose a valid date and time.";
    if (
      scheduleType === "interval" &&
      (!Number.isFinite(Number(intervalSeconds)) || Number(intervalSeconds) < 1)
    )
      return "Interval must be at least one second.";
    if (
      (scheduleType === "daily" || scheduleType === "weekly") &&
      !/^([01]\d|2[0-3]):[0-5]\d$/.test(localTime)
    )
      return "Choose a valid local execution time.";
    if (
      scheduleType === "weekly" &&
      (Number(weekday) < 1 || Number(weekday) > 7)
    )
      return "Choose a weekday.";
    if (actionType === "notification" && (!title.trim() || !body.trim()))
      return "Add a notification title and message.";
    if (actionType === "ai_prompt" && !prompt.trim())
      return "Add an AI prompt.";
    if (
      actionType === "synthetic_messenger" &&
      (!accountId.trim() || !chatId.trim() || !body.trim())
    )
      return "Add the synthetic account, chat, and message.";
    return null;
  };
  const makeSchedule = (): TaskSchedule => {
    if (scheduleType === "one_time")
      return { type: "one_time", at: new Date(firstDue).toISOString() };
    if (scheduleType === "interval")
      return {
        type: "interval",
        seconds: Math.max(1, Number(intervalSeconds) || 1),
      };
    const [hour, minute] = localTime.split(":").map(Number);
    if (scheduleType === "daily") return { type: "daily", hour, minute };
    return { type: "weekly", weekday: Number(weekday), hour, minute };
  };
  const makeAction = (): TaskAction =>
    actionType === "notification"
      ? { type: "notification", title, body }
      : actionType === "ai_prompt"
        ? { type: "ai_prompt", prompt }
        : {
            type: "synthetic_messenger",
            account_id: accountId,
            chat_id: chatId,
            body,
          };
  const save = () => {
    const validation = validate();
    if (validation) {
      setMessage(validation);
      return;
    }
    const schedule = makeSchedule();
    const draft: TaskDraft = {
      name: name.trim(),
      schedule,
      action: makeAction(),
      timezone: timezone.trim(),
      next_due_at: new Date(firstDue).toISOString(),
      enabled,
    };
    setBusy(true);
    const request = editing
      ? updateTask({
          ...editing,
          ...draft,
          state: enabled ? "enabled" : "disabled",
          next_due_at: draft.next_due_at,
        })
      : createTask(draft);
    void request
      .then(() => {
        setMessage(editing ? "Task updated." : "Task created.");
        clearForm();
        refresh();
      })
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string" ? error : "Task could not be saved.",
        ),
      )
      .finally(() => setBusy(false));
  };
  const toggle = (task: ScheduledTask) => {
    void setTaskState(
      task.id,
      task.state === "enabled" ? "disabled" : "enabled",
    )
      .then(refresh)
      .catch(() => setMessage("Task state could not be changed."));
  };
  const run = (task: ScheduledTask) => {
    setMessage(`Running ${task.name} now…`);
    void runTaskNow(task.id)
      .then((ran) =>
        setMessage(
          ran
            ? "Task run completed; see execution history."
            : "Task was not available for execution.",
        ),
      )
      .then(refresh)
      .catch((error: unknown) =>
        setMessage(typeof error === "string" ? error : "Task could not run."),
      );
  };
  const showHistory = (task: ScheduledTask) => {
    void getTaskHistory(task.id)
      .then((runs) =>
        setHistory((current) => ({ ...current, [task.id]: runs })),
      )
      .catch(() => setMessage("Task history could not be loaded."));
  };
  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">Task scheduler</span>
          <h2>{editing ? "Edit task" : "Create a task"}</h2>
          <p>
            Persisted locally. Missed recurring occurrences are skipped safely
            and unfinished runs are recovered by the runtime.
          </p>
        </div>
        <Button variant="secondary" onClick={clearForm}>
          New task
        </Button>
      </div>
      <div className="form-grid two">
        <Field label="Task name">
          <input
            aria-label="Task name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Task name"
            className="ui-input"
          />
        </Field>
        <Field label="Timezone">
          <input
            aria-label="Task timezone"
            value={timezone}
            onChange={(event) => setTimezone(event.target.value)}
            placeholder="Asia/Tashkent"
            className="ui-input"
          />
        </Field>
        <Field label="Schedule">
          <select
            aria-label="Schedule type"
            value={scheduleType}
            onChange={(event) =>
              setScheduleType(event.target.value as TaskSchedule["type"])
            }
            className="ui-input ui-select"
          >
            <option value="one_time">One-time</option>
            <option value="interval">Recurring interval</option>
            <option value="daily">Daily</option>
            <option value="weekly">Weekly</option>
          </select>
        </Field>
        {scheduleType === "interval" ? (
          <Field label="Interval (seconds)">
            <input
              aria-label="Interval seconds"
              type="number"
              min="1"
              value={intervalSeconds}
              onChange={(event) => setIntervalSeconds(event.target.value)}
              className="ui-input"
            />
          </Field>
        ) : (
          <Field label="First execution">
            <input
              aria-label="First execution"
              type="datetime-local"
              value={firstDue}
              onChange={(event) => setFirstDue(event.target.value)}
              className="ui-input"
            />
          </Field>
        )}
        {(scheduleType === "daily" || scheduleType === "weekly") && (
          <Field label="Local time">
            <input
              aria-label="Local execution time"
              type="time"
              value={localTime}
              onChange={(event) => setLocalTime(event.target.value)}
              className="ui-input"
            />
          </Field>
        )}
        {scheduleType === "weekly" && (
          <Field label="Weekday">
            <select
              aria-label="Weekday"
              value={weekday}
              onChange={(event) => setWeekday(event.target.value)}
              className="ui-input ui-select"
            >
              <option value="1">Monday</option>
              <option value="2">Tuesday</option>
              <option value="3">Wednesday</option>
              <option value="4">Thursday</option>
              <option value="5">Friday</option>
              <option value="6">Saturday</option>
              <option value="7">Sunday</option>
            </select>
          </Field>
        )}
        <Field label="Action">
          <select
            aria-label="Task action"
            value={actionType}
            onChange={(event) =>
              setActionType(event.target.value as TaskAction["type"])
            }
            className="ui-input ui-select"
          >
            <option value="notification">Desktop notification</option>
            <option value="ai_prompt">Standalone AI prompt</option>
            <option value="synthetic_messenger">
              Synthetic messenger action
            </option>
          </select>
        </Field>
        {actionType === "ai_prompt" ? (
          <Field label="Prompt">
            <textarea
              aria-label="Task AI prompt"
              value={prompt}
              onChange={(event) => setPrompt(event.target.value)}
              rows={3}
              className="ui-input"
            />
          </Field>
        ) : (
          <Field
            label={
              actionType === "notification" ? "Message" : "Synthetic message"
            }
          >
            <textarea
              aria-label="Task body"
              value={body}
              onChange={(event) => setBody(event.target.value)}
              rows={3}
              className="ui-input"
            />
          </Field>
        )}
        {actionType === "notification" && (
          <Field label="Notification title">
            <input
              aria-label="Notification title"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder="Notification title"
              className="ui-input"
            />
          </Field>
        )}
        {actionType === "synthetic_messenger" && (
          <>
            <Field label="Synthetic account">
              <input
                aria-label="Synthetic account"
                value={accountId}
                onChange={(event) => setAccountId(event.target.value)}
                className="ui-input"
              />
            </Field>
            <Field label="Synthetic chat">
              <input
                aria-label="Synthetic chat"
                value={chatId}
                onChange={(event) => setChatId(event.target.value)}
                className="ui-input"
              />
            </Field>
          </>
        )}
      </div>
      <div className="control-row form-actions">
        <Toggle label="Enabled" checked={enabled} onChange={setEnabled} />
        <Button disabled={busy} onClick={save}>
          {busy ? "Saving…" : editing ? "Save changes" : "Create task"}
        </Button>
        {editing && (
          <Button variant="ghost" onClick={clearForm}>
            Cancel edit
          </Button>
        )}
      </div>
      <div className="task-list">
        {tasks.length === 0 ? (
          <EmptyState
            icon={<ListTodo size={22} />}
            title="No tasks yet"
            body="Create a task to schedule a local notification or synthetic action."
          />
        ) : (
          tasks.map((task) => (
            <TaskRow
              key={task.id}
              task={task}
              history={history[task.id]}
              onToggle={toggle}
              onRun={run}
              onHistory={showHistory}
              onEdit={loadTask}
              onCancel={() =>
                void setTaskState(task.id, "cancelled").then(refresh)
              }
              onDelete={() => {
                if (window.confirm("Delete this task?"))
                  void deleteTask(task.id).then(refresh);
              }}
            />
          ))
        )}
      </div>
      <p role="status" className="inline-message warning-text">
        {message}
      </p>
    </section>
  );
}
function TaskRow({
  task,
  history,
  onToggle,
  onRun,
  onHistory,
  onEdit,
  onCancel,
  onDelete,
}: {
  task: ScheduledTask;
  history?: TaskRun[];
  onToggle: (task: ScheduledTask) => void;
  onRun: (task: ScheduledTask) => void;
  onHistory: (task: ScheduledTask) => void;
  onEdit: (task: ScheduledTask) => void;
  onCancel: () => void;
  onDelete: () => void;
}) {
  return (
    <article className="task-row" data-status={statusTone(task.state)}>
      <div>
        <div className="task-title-row">
          <strong>{task.name}</strong>
          <StateBadge value={task.state} />
        </div>
        <p>
          {task.action.type.replaceAll("_", " ")} · next{" "}
          {task.next_due_at
            ? formatTaskTime(task.next_due_at)
            : "not scheduled"}{" "}
          · {task.timezone}
        </p>
      </div>
      <div className="task-actions">
        {task.state !== "cancelled" && (
          <Button variant="link" onClick={() => onToggle(task)}>
            {task.state === "enabled" ? "Disable" : "Enable"}
          </Button>
        )}
        <Button
          variant="link"
          disabled={task.state !== "enabled"}
          onClick={() => onRun(task)}
        >
          Run now
        </Button>
        <Button variant="link" onClick={() => onHistory(task)}>
          History
        </Button>
        <Button
          variant="link"
          disabled={task.state === "cancelled"}
          onClick={() => onEdit(task)}
        >
          Edit
        </Button>
        {task.state !== "cancelled" && (
          <Button variant="link" onClick={onCancel}>
            Cancel
          </Button>
        )}
        <Button variant="link-danger" onClick={onDelete}>
          Delete
        </Button>
      </div>
      {history && (
        <div className="history-list">
          {history.length === 0 ? (
            <span>No executions yet.</span>
          ) : (
            history.map((run) => (
              <span className="status-entry" data-status={taskRunTone(run.state)} key={run.id}>
                {formatTaskTime(run.scheduled_at)} · <span className="mono">{run.state}</span>
                {run.error ? (
                  <>
                    {" · "}
                    <TechnicalText text={run.error} />
                  </>
                ) : null}
              </span>
            ))
          )}
        </div>
      )}
    </article>
  );
}
function defaultTaskDateTime() {
  return new Date(Date.now() + 60_000).toISOString().slice(0, 16);
}
function formatTaskTime(value: string) {
  return new Date(value).toLocaleString();
}

function AiProviderPanel() {
  const [settings, setSettings] = useState<AiProviderSettings>({
    provider: "mock",
    endpoint: "",
    model: "synthetic-demo",
    enabled: false,
    api_key_configured: false,
  });
  const [apiKey, setApiKey] = useState("");
  const [prompt, setPrompt] = useState(
    "Summarize this synthetic note in one sentence.",
  );
  const [response, setResponse] = useState<AiResponse | null>(null);
  const [message, setMessage] = useState("Loading provider settings…");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void getAiProviderSettings()
      .then((next) => {
        setSettings(next);
        setMessage(
          "Provider settings are local and disabled until explicitly authorized.",
        );
      })
      .catch(() =>
        setMessage("AI settings are available only inside the desktop shell."),
      );
  }, []);
  const save = () => {
    setBusy(true);
    void saveAiProviderSettings(
      { ...settings, api_key_configured: false },
      apiKey,
    )
      .then((next) => {
        setSettings(next);
        setApiKey("");
        setMessage(
          "Saved locally. No Telegram or other messenger data is sent to the provider.",
        );
      })
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string"
            ? error
            : "Provider settings could not be saved.",
        ),
      )
      .finally(() => setBusy(false));
  };
  const testConnection = () => {
    setBusy(true);
    setMessage("Testing the explicitly configured provider…");
    void testAiProviderConnection()
      .then((next) => setMessage(next.message))
      .catch(() => setMessage("Provider connection could not be tested."))
      .finally(() => setBusy(false));
  };
  const generate = () => {
    setBusy(true);
    setResponse(null);
    setMessage("Generating from standalone playground text…");
    void completeAiPrompt(prompt)
      .then((next) => {
        setResponse(next);
        setMessage(
          "Completed. This request was independent of Telegram and messenger data.",
        );
      })
      .catch(() => setMessage("AI request could not be completed."))
      .finally(() => setBusy(false));
  };
  const cancel = () => {
    void cancelAiRequest()
      .then((next) => setMessage(next.message))
      .catch(() =>
        setMessage("AI request cancellation could not be requested."),
      );
  };
  const externalProvider = settings.provider !== "mock";
  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">Provider configuration</span>
          <h2>Standalone AI playground</h2>
          <p>
            Use synthetic or user-entered text only. External providers require
            explicit configuration and authorization.
          </p>
        </div>
        <StateBadge
          value={
            settings.enabled ? "Explicitly enabled" : "Disabled by default"
          }
        />
      </div>
      <div className="form-grid three">
        <Field label="Provider">
          <select
            aria-label="AI provider"
            value={settings.provider}
            onChange={(event) =>
              setSettings({
                ...settings,
                provider: event.target.value as AiProviderSettings["provider"],
              })
            }
            className="ui-input ui-select"
          >
            <option value="mock">Mock provider</option>
            <option value="ollama">Local Ollama</option>
            <option value="open_ai_compatible">
              OpenAI-compatible endpoint
            </option>
          </select>
        </Field>
        <Field label="Endpoint">
          <input
            aria-label="AI provider endpoint"
            value={settings.endpoint}
            onChange={(event) =>
              setSettings({ ...settings, endpoint: event.target.value })
            }
            placeholder={
              settings.provider === "ollama"
                ? "Optional: http://127.0.0.1:11434"
                : settings.provider === "mock"
                  ? "Not used by mock provider"
                  : "https://provider.example/v1"
            }
            className="ui-input"
          />
        </Field>
        <Field label="Model">
          <input
            aria-label="AI provider model"
            value={settings.model}
            onChange={(event) =>
              setSettings({ ...settings, model: event.target.value })
            }
            placeholder="Model name"
            className="ui-input"
          />
        </Field>
      </div>
      <div className="control-row provider-actions">
        <input
          aria-label="AI provider API key"
          type="password"
          autoComplete="off"
          value={apiKey}
          onChange={(event) => setApiKey(event.target.value)}
          placeholder={
            externalProvider
              ? settings.api_key_configured
                ? "API key stored in OS vault (blank keeps it)"
                : "API key (stored only in OS vault)"
              : "No key required for mock provider"
          }
          disabled={!externalProvider}
          className="ui-input"
        />
        <label className="checkbox-label">
          <input
            type="checkbox"
            checked={settings.enabled}
            onChange={(event) =>
              setSettings({ ...settings, enabled: event.target.checked })
            }
          />{" "}
          Allow provider use
        </label>
        <Button disabled={busy} onClick={save}>
          {busy ? "Saving…" : "Save"}
        </Button>
        <Button
          variant="secondary"
          disabled={busy || !settings.enabled}
          onClick={testConnection}
        >
          Test connection
        </Button>
      </div>
      <div className="credential-row">
        <span>
          <KeyRound size={14} /> Credential:{" "}
          {settings.api_key_configured
            ? "stored in OS vault"
            : "not configured"}
        </span>
        {externalProvider && (
          <Button
            variant="link-danger"
            disabled={busy || !settings.api_key_configured}
            onClick={() => {
              setBusy(true);
              void removeAiProviderKey()
                .then(setSettings)
                .then(() =>
                  setMessage("Provider API key removed from the OS vault."),
                )
                .catch(() =>
                  setMessage("Provider API key could not be removed."),
                )
                .finally(() => setBusy(false));
            }}
          >
            Remove stored key
          </Button>
        )}
      </div>
      <div className="subpanel playground">
        <div className="panel-heading compact">
          <div>
            <span className="eyebrow">Playground</span>
            <h3>Try a prompt</h3>
          </div>
          <span className="privacy-label">
            <LockKeyhole size={14} /> Messenger data excluded
          </span>
        </div>
        <textarea
          aria-label="AI playground prompt"
          value={prompt}
          onChange={(event) => setPrompt(event.target.value)}
          rows={5}
          className="ui-input"
        />
        <div className="control-row">
          <Button
            disabled={busy || !settings.enabled || !prompt.trim()}
            onClick={generate}
          >
            {busy ? "Working…" : "Generate response"}
          </Button>
          <Button variant="secondary" disabled={!busy} onClick={cancel}>
            Cancel request
          </Button>
        </div>
        {response && (
          <div className="response-box">
            <span>
              {response.provider} · {response.model}
            </span>
            <p>{response.text}</p>
          </div>
        )}
      </div>
      <p role="status" className="inline-message warning-text">
        {message}
      </p>
    </section>
  );
}

function Button({
  children,
  variant = "primary",
  icon,
  disabled,
  onClick,
  title,
}: {
  children: ReactNode;
  variant?:
    | "primary"
    | "secondary"
    | "ghost"
    | "danger"
    | "warning"
    | "link"
    | "link-danger"
    | "accent-outline";
  icon?: ReactNode;
  disabled?: boolean;
  onClick?: () => void;
  /** Tooltip; also explains why a disabled action is unavailable. */
  title?: string;
}) {
  return (
    <button
      className={`button ${variant}`}
      disabled={disabled}
      onClick={onClick}
      title={title}
    >
      {icon}
      {children}
    </button>
  );
}
function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="field">
      <span>{label}</span>
      {children}
    </label>
  );
}
function Toggle({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="toggle-control">
      <span>{label}</span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
    </label>
  );
}
function PageHeader({
  eyebrow,
  title,
  description,
  action,
}: {
  eyebrow: string;
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="page-header">
      <div>
        <span className="eyebrow">{eyebrow}</span>
        <h1>{title}</h1>
        <p>{description}</p>
      </div>
      {action && <div>{action}</div>}
    </div>
  );
}
function SectionHeading({
  eyebrow,
  title,
  action,
}: {
  eyebrow: string;
  title: string;
  action?: ReactNode;
}) {
  return (
    <div className="section-heading">
      <div>
        <span className="eyebrow">{eyebrow}</span>
        <h2>{title}</h2>
      </div>
      {action}
    </div>
  );
}
function StateBadge({ value }: { value: string }) {
  return (
    <span className="state-badge" data-status={statusTone(value)}>
      {value}
    </span>
  );
}
function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="metric">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}
function Detail({
  label,
  value,
  mono = false,
  emphasis = false,
  status,
}: {
  label: string;
  value: string;
  /** Technical/data value (ID, code, state name): monospace, no casing. */
  mono?: boolean;
  /** Primary field in a diagnostics grid. */
  emphasis?: boolean;
  status?: StatusTone;
}) {
  return (
    <div
      className={`detail${mono ? " is-mono" : ""}${emphasis ? " is-emphasis" : ""}`}
      data-status={status}
    >
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}
function TechnicalText({ text }: { text: string }) {
  return (
    <>
      {codeSegments(text).map((segment, index) =>
        segment.code ? (
          <code className="mono" key={index}>
            {segment.text}
          </code>
        ) : (
          segment.text
        ),
      )}
    </>
  );
}
function ConnectionSummary({
  name,
  tone,
  status,
  icon,
}: {
  name: string;
  tone: string;
  status: string;
  icon: ReactNode;
}) {
  return (
    <div className={`connection-summary ${tone}`} data-status={statusTone(status)}>
      <span className="summary-icon">{icon}</span>
      <div>
        <strong>{name}</strong>
        <span>{status}</span>
      </div>
      <ArrowRight size={15} />
    </div>
  );
}
function Feature({
  icon,
  title,
  body,
}: {
  icon: ReactNode;
  title: string;
  body: string;
}) {
  return (
    <article className="feature">
      <span className="feature-icon">{icon}</span>
      <div>
        <h3>{title}</h3>
        <p>{body}</p>
      </div>
    </article>
  );
}
function EmptyState({
  icon,
  title,
  body,
  action,
  onAction,
}: {
  icon: ReactNode;
  title: string;
  body: string;
  action?: string;
  onAction?: () => void;
}) {
  return (
    <div className="empty-state">
      <span className="empty-icon">{icon}</span>
      <h3>{title}</h3>
      <p>{body}</p>
      {action && (
        <button className="empty-action" onClick={onAction} disabled={!onAction}>
          {action} <ArrowRight size={14} />
        </button>
      )}
    </div>
  );
}

function AuthorizationNotice({
  id,
  title,
  body,
  tone,
}: {
  id?: string;
  title: string;
  body: string;
  tone: "warning" | "loading" | "success" | "danger" | "neutral";
}) {
  const icon =
    tone === "success" ? (
      <ShieldCheck size={20} />
    ) : tone === "danger" ? (
      <TriangleAlert size={20} />
    ) : tone === "loading" ? (
      <RefreshCw size={20} />
    ) : (
      <CircleHelp size={20} />
    );
  return (
    <div
      id={id}
      className={`notice-banner ${tone}`}
      role={tone === "danger" || tone === "warning" ? "alert" : "status"}
    >
      <span>{icon}</span>
      <span>
        <strong>{title}</strong>
        <br />
        <TechnicalText text={body} />
      </span>
    </div>
  );
}

export default App;
