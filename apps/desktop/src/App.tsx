import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import {
  ArrowRight,
  Activity,
  MessagesSquare,
  Bot,
  Check,
  ChevronDown,
  ChevronLeft,
  CircleHelp,
  Cloud,
  Download,
  ExternalLink,
  FileText,
  Info,
  EyeOff,
  Languages,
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
  RotateCcw,
  Send,
  ShieldCheck,
  Sparkles,
  Sun,
  TriangleAlert,
  WifiOff,
  X,
} from "lucide-react";
import { NAV_ITEMS, type PageId, pageTitle } from "./lib/navigation";
import { NotificationBell } from "./components/NotificationBell";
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
import { AiModelsPage } from "./components/AiConnections";
import { InfoTip } from "./components/InfoTip";
import { TaskAssistantPage } from "./components/TaskAssistant";
import { THEME_EVENT } from "./lib/assistant";
import { MissionFields, MissionsPanel } from "./components/TelegramMissions";
import { CheckInFields, CheckInsPanel } from "./components/TelegramCheckIns";
import {
  TASK_CATEGORIES,
  countByCategory,
  filterTasks,
  pruneSelection,
  sortTasks,
  type TaskCategory,
} from "./lib/taskList";
import {
  checkInAction,
  checkInFormFromAction,
  defaultCheckInForm,
  validateCheckInForm,
} from "./lib/checkIns";
import {
  defaultMissionForm,
  missionAction,
  missionFormFromAction,
  validateMissionForm,
} from "./lib/missions";
import { chatAiMode, coveredByEveryone } from "./lib/aiConnections";
import { useTelegramAiAccess } from "./lib/aiAccessStore";
import {
  fitWithin,
  formatBytes,
  formatDuration,
  mediaBlobType,
  mediaPresentation,
  minithumbnailSrc,
  playbackProgress,
  waveformBars,
  type MediaPresentation,
} from "./lib/telegramMedia";
import { mediaKey, telegramMediaUrls } from "./lib/telegramMediaCache";
import QRCode from "qrcode";
import { LANGUAGES, useI18n, type Language, type MessageKey } from "./lib/i18n";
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
  cancelTelegramAuthorization,
  createTelegramAccount,
  createTask,
  deleteMaxCredential,
  deleteTask,
  disconnectSyntheticTelegram,
  getRuntimeSettings,
  getRuntimeStatus,
  onOpenPage,
  onRuntimeSettings,
  onRuntimeStatus,
  getSyntheticChats,
  getSyntheticMessages,
  getSyntheticTelegramAccounts,
  getTaskHistory,
  getTasks,
  getTelegramAuthorizationStatus,
  getTelegramAccountInfo,
  getTelegramAccounts,
  getTelegramChats,
  getTelegramChatPhoto,
  getTelegramChatAiNote,
  setTelegramChatAiNote,
  getTelegramMessageMedia,
  getTelegramMessages,
  onTelegramMessages,
  getTelegramStatus,
  logoutTelegramAccount,
  removeTelegramAccount,
  runTaskNow,
  saveMaxCredential,
  sendSyntheticMessage,
  saveTelegramDocument,
  setTelegramAiAccess,
  setTelegramAutoReply,
  setTelegramChatAiMode,
  suggestTelegramReply,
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
  testMaxConnection,
  updateRuntimeStatus,
  updateTask,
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
  type TelegramChatAiMode,
  type TelegramClientMessage,
  type TelegramMedia,
  type TelegramReplySuggestion,
  type TelegramStatus,
} from "./lib/runtime";
import {
  fallbackStatus,
  type RuntimeSettings,
  type RuntimeStatus,
} from "./lib/status";

type Theme = "dark" | "light" | "mint";
type LightTheme = Exclude<Theme, "dark">;

const THEME_CLASS: Record<Theme, string> = {
  dark: "theme-dark",
  light: "theme-light",
  mint: "theme-mint",
};

/** WALL-E app mark (same artwork as the window/taskbar icon). */
function BrandLogo() {
  return (
    <svg className="brand-mark" viewBox="0 0 200 200" aria-hidden="true">
      <defs>
        <linearGradient id="brand-logo-bg" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#231f42" />
          <stop offset="1" stopColor="#0d0b14" />
        </linearGradient>
      </defs>
      <rect width="200" height="200" fill="url(#brand-logo-bg)" />
      <g transform="translate(36 36) scale(.68)">
        <path
          d="M58 38h84a38 38 0 0 1 38 38v31a38 38 0 0 1-38 38H92l-38 28 4-30.5A38 38 0 0 1 20 107V76a38 38 0 0 1 38-38z"
          fill="#e9c46a"
        />
        <circle cx="70" cy="90" r="24" fill="#0d0b14" />
        <circle cx="130" cy="90" r="24" fill="#0d0b14" />
        <circle cx="77" cy="83" r="8" fill="#f6ead0" />
        <circle cx="137" cy="83" r="8" fill="#f6ead0" />
      </g>
    </svg>
  );
}

function readTheme(): Theme {
  try {
    const saved = window.localStorage.getItem("walle-theme");
    return saved === "light" || saved === "mint" ? saved : "dark";
  } catch {
    return "dark";
  }
}

/** The light variant the top-bar toggle returns to after dark mode. */
function readLightTheme(): LightTheme {
  try {
    return window.localStorage.getItem("walle-light-theme") === "mint" ? "mint" : "light";
  } catch {
    return "light";
  }
}
type RuntimeCommand =
  | "pause_automation"
  | "resume_automation"
  | "emergency_stop"
  | "reset_emergency_stop";

function App() {
  const { t, tx, language, setLanguage } = useI18n();
  const [activePage, setActivePage] = useState<PageId>("overview");
  const [theme, setTheme] = useState<Theme>(readTheme);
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
    try {
      window.localStorage.setItem("walle-theme", theme);
      if (theme !== "dark") window.localStorage.setItem("walle-light-theme", theme);
    } catch {
      // Storage can be unavailable; the theme then resets on the next launch.
    }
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
    // Pause, resume and emergency stop from the tray or the assistant chat.
    const unlistenStatus = onRuntimeStatus((next) => {
      if (active) setStatus(next);
    }).catch(() => undefined);
    const unlistenSettings = onRuntimeSettings((next) => {
      if (active) setSettings(next);
    }).catch(() => undefined);
    // Theme chosen in the assistant chat (/settings theme).
    const onTheme = (event: Event) => {
      const value = (event as CustomEvent<unknown>).detail;
      if (value === "dark" || value === "light" || value === "mint") setTheme(value);
    };
    window.addEventListener(THEME_EVENT, onTheme);
    // Tray "Open Assistant".
    const unlistenPage = onOpenPage((page) => {
      if (active && NAV_ITEMS.some((item) => item.id === page)) setActivePage(page as PageId);
    }).catch(() => undefined);
    return () => {
      active = false;
      window.clearInterval(interval);
      void unlistenStatus.then((stop) => stop?.());
      void unlistenSettings.then((stop) => stop?.());
      window.removeEventListener(THEME_EVENT, onTheme);
      void unlistenPage.then((stop) => stop?.());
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
      case "assistant":
        return <TaskAssistantPage />;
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
        return (
          <SettingsPage
            {...controls}
            onSettingsSaved={setSettings}
            theme={theme}
            setTheme={setTheme}
            language={language}
            setLanguage={setLanguage}
          />
        );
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
      className={`app-shell ${THEME_CLASS[theme]}`}
    >
      <aside
        id="workspace-sidebar"
        className={`sidebar${sidebarCollapsed ? " is-collapsed" : ""}`}
      >
        <button
          className="sidebar-toggle"
          aria-controls="workspace-sidebar"
          aria-expanded={!sidebarCollapsed}
          aria-label={sidebarCollapsed ? t("Expand sidebar") : t("Collapse sidebar")}
          title={sidebarCollapsed ? t("Expand sidebar") : t("Collapse sidebar")}
          onClick={() => setSidebarCollapsed((collapsed) => !collapsed)}
        >
          <ChevronLeft size={14} />
        </button>
        <div className="brand-block">
          <BrandLogo />
          <div className="brand-text">
            <p className="brand-name">WALL-E</p>
            <p className="brand-caption">{t("Local automation")}</p>
          </div>
        </div>
        <nav className="sidebar-nav" aria-label={t("Primary navigation")}>
          <p className="nav-label">{t("Workspace")}</p>
          {NAV_ITEMS.slice(0, 9).map((item) => (
            <NavButton
              key={item.id}
              item={item}
              active={activePage === item.id}
              collapsed={sidebarCollapsed}
              onClick={setActivePage}
            />
          ))}
          <p className="nav-label nav-label-spaced">{t("Tools")}</p>
          <NavButton
            item={NAV_ITEMS[9]}
            active={activePage === "developer-tools"}
            collapsed={sidebarCollapsed}
            onClick={setActivePage}
          />
        </nav>
        <div className="sidebar-footer">
          <div className="privacy-note" title={sidebarCollapsed ? t("Local-first workspace") : undefined}>
            <LockKeyhole size={15} />
            <span className="sidebar-text">
              {t("Local-first workspace")}
              <InfoTip text={t("WALL-E is a third-party application. Connections are always user-authorized.")} />
            </span>
          </div>
        </div>
      </aside>
      <div className="app-main">
        <header className={`topbar${activePage === "chats" ? " is-compact" : ""}`}>
          {activePage === "chats" ? (
            <div className="breadcrumb">
              <span>WALL-E</span>
              <span aria-hidden="true">/</span>
              <strong>{tx(pageTitle(activePage))}</strong>
            </div>
          ) : (
            <div className="breadcrumb">
              <span>{t("Workspace")}</span>
              <ChevronDown size={14} />
              <strong>{tx(pageTitle(activePage))}</strong>
            </div>
          )}
          <div className="topbar-actions">
            <AutoReplySwitch automationPaused={status.automation_paused} />
            <NotificationBell onOpenChats={() => setActivePage("chats")} />
            <div
              className="language-switch"
              role="group"
              aria-label={t("Interface language")}
            >
              {LANGUAGES.map((option) => (
                <button
                  key={option.id}
                  className={option.id === language ? "is-selected" : undefined}
                  aria-pressed={option.id === language}
                  title={option.nativeName}
                  lang={option.id}
                  onClick={() => setLanguage(option.id)}
                >
                  {option.short}
                </button>
              ))}
            </div>
            <span
              className={`runtime-pill ${status.emergency_stop ? "is-danger" : status.automation_paused ? "is-warning" : "is-ready"}`}
            >
              <span className="status-dot" />{" "}
              {status.emergency_stop
                ? t("Emergency stop")
                : status.automation_paused
                  ? t("Automation paused")
                  : t("Runtime ready")}
            </span>
            <button
              className="icon-button"
              title={theme === "dark" ? t("Switch to light theme") : t("Switch to dark theme")}
              aria-label={theme === "dark" ? t("Switch to light theme") : t("Switch to dark theme")}
              onClick={() => setTheme(theme === "dark" ? readLightTheme() : "dark")}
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

/** Top-bar switch for AI automatic replies, available on every page. */
function AutoReplySwitch({ automationPaused }: { automationPaused: boolean }) {
  const { t } = useI18n();
  const [access, setAccess] = useTelegramAiAccess();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (!access) return null;
  const on = access.enabled && access.auto_reply.enabled;
  const toggle = () => {
    setBusy(true);
    setError("");
    const next = !on;
    // Turning automatic replies on also turns on AI access to Telegram,
    // which they need; turning them off leaves suggestions alone.
    const enableAccess = next && !access.enabled ? setTelegramAiAccess(true) : Promise.resolve(access);
    void enableAccess
      .then((current) => setTelegramAutoReply({ ...current.auto_reply, enabled: next }))
      .then(setAccess)
      .catch((reason: unknown) =>
        setError(typeof reason === "string" ? reason : t("The setting could not be saved.")),
      )
      .finally(() => setBusy(false));
  };
  const chats = access.auto_chats.length;
  const title = error
    ? error
    : on
      ? automationPaused
        ? t("Automatic replies are on, but automation is paused, so nothing is sent. Resume automation on the Automation page.")
        : t("AI replies automatically in {count} chats set to Auto. Click to turn off.", { count: chats })
      : t("Automatic replies are off. Click to turn on for chats set to Auto.");
  return (
    <button
      className={`auto-reply-switch${on ? (automationPaused ? " is-waiting" : " is-on") : ""}`}
      role="switch"
      aria-checked={on}
      disabled={busy}
      title={title}
      onClick={toggle}
    >
      <Bot size={14} aria-hidden="true" />
      <span>{t("AI auto-reply")}</span>
      <span className="auto-reply-switch-track" aria-hidden="true">
        <span className="auto-reply-switch-thumb" />
      </span>
    </button>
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
  const { tx } = useI18n();
  const Icon = item.icon;
  const label = tx(item.label);
  // Collapsed: the visible label is hidden, so the button carries it as its
  // accessible name and as a CSS tooltip instead of the native title.
  return (
    <button
      className={`nav-button ${active ? "is-active" : ""}`}
      aria-current={active ? "page" : undefined}
      aria-label={collapsed ? label : undefined}
      data-tooltip={collapsed ? label : undefined}
      title={collapsed ? undefined : tx(item.description)}
      onClick={() => onClick(item.id)}
    >
      <Icon size={18} />
      <span className="sidebar-text">{label}</span>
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
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Workspace")}
        title={t("Good to see you")}
        description={t("Your local command center for user-approved communication automation.")}
        action={
          <Button
            icon={<ArrowRight size={16} />}
            onClick={() => onNavigate("tasks")}
          >
            {t("View tasks")}
          </Button>
        }
      />
      <div className="overview-grid">
        <section className="hero-panel">
          <div className="hero-copy">
            <span className="eyebrow">{t("Runtime overview")}</span>
            <h2>
              {status.background_active
                ? t("Your workspace is active")
                : t("Your workspace is waiting")}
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
              label={t("Active accounts")}
              value={String(status.active_accounts)}
            />
            <Metric
              label={t("Scheduled tasks")}
              value={String(status.active_tasks)}
            />
            <Metric
              label={t("Runtime mode")}
              value={status.mode === "mock_only" ? t("Safe mode") : status.mode}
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
          eyebrow={t("Connections")}
          title={t("Your messengers")}
          action={
            <Button
              variant="ghost"
              icon={<ArrowRight size={15} />}
              onClick={() => onNavigate("accounts")}
            >
              {t("Manage accounts")}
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
            name={t("Other platforms")}
            tone="neutral"
            status="Official onboarding required"
            icon={<CircleHelp size={19} />}
          />
        </div>
      </section>
      <section className="section-block">
        <SectionHeading
          eyebrow={t("Privacy by design")}
          title={t("Built to keep control local")}
        />
        <div className="feature-grid">
          <Feature
            icon={<ShieldCheck size={19} />}
            title={t("Protected by default")}
            body={t("Credentials stay in the native vault and authorization gates remain closed until you choose otherwise.")}
          />
          <Feature
            icon={<EyeOff size={19} />}
            title={t("Private by default")}
            body={t("Messenger data stays outside the standalone AI playground unless a future, explicit consent path says otherwise.")}
          />
          <Feature
            icon={<Laptop size={19} />}
            title={t("Runs on your desktop")}
            body={t("The Rust runtime owns lifecycle and scheduling without requiring a centralized WALL-E backend.")}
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
  const { t, tx } = useI18n();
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
          typeof error === "string" ? error : t("The account could not be added."),
        ),
      );
  };

  return (
    <>
      <PageHeader
        eyebrow={t("Accounts")}
        title={t("Connect your services")}
        description={t("Each messenger keeps its own official account model and authorization lifecycle. WALL-E never impersonates a provider.")}
      />
      <div className="platform-list">
        <TelegramPanel
          status={telegramStatus}
          onConnect={() => onConnect("telegram-primary")}
        />
        <section className="panel platform-panel platform-telegram">
          <div className="panel-heading">
            <div>
              <span className="eyebrow">{t("Telegram accounts")}</span>
              <h2>
                {t("Account sessions")}
                <InfoTip text={t("Each account has its own TDLib session and vault key. Add another account only when the authorization gate is ready.")} />
              </h2>
            </div>
            <span className="status-pill">{t("{count} known", { count: accounts.length })}</span>
          </div>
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
                      {account.authenticated ? t("Connected") : tx(account.state.replaceAll("_", " "))}
                    </small>
                  </span>
                </button>
                <Button
                  variant="link-danger"
                  onClick={() => {
                    void removeTelegramAccount(account.account_id)
                      .then(() => setAccounts((current) => current.filter((item) => item.account_id !== account.account_id)))
                      .catch((error: unknown) => setAccountError(typeof error === "string" ? error : t("The account could not be removed.")));
                  }}
                >
                  {t("Remove")}
                </Button>
              </div>
            ))}
          </div>
          <div className="auth-input-row">
            <input
              className="ui-input"
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder={t("Label for another account")}
              aria-label={t("New Telegram account label")}
            />
            <Button disabled={!label.trim()} onClick={addAccount}>
              {t("Add account")}
            </Button>
          </div>
          {accountError && <p className="inline-message warning-text">{accountError}</p>}
        </section>
        <MaxAccountPanel />
        <MessengerConnectionCard
          name="Viber"
          tone="viber"
          icon={<Send size={21} />}
          accountType={t("Viber Bot")}
          availability="Not available in this build"
          description={t("Viber's official bot API is designed for bot accounts. A native account adapter is not enabled in WALL-E yet.")}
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
  const { t } = useI18n();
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
  const [aiDraft, setAiDraft] = useState<{
    chat: string;
    suggestion: TelegramReplySuggestion;
  } | null>(null);
  const [aiAccess, setAiAccess] = useTelegramAiAccess();
  const [aiBusy, setAiBusy] = useState(false);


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
      .catch(() => setError(t("Telegram accounts could not be loaded.")));
  }, [telegramStatus?.authorization_ready, t]);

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
        setError(typeof next === "string" ? next : t("Telegram chats could not be loaded.")),
      )
      .finally(() => setLoading(false));
  }, [accountId, query, t]);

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
            setError(typeof next === "string" ? next : t("Messages could not be loaded."));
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
  }, [accountId, chatId, t]);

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
  const chatKey = `${accountId}:${chatId}`;
  // A draft belongs to the chat it was made for and hides when you switch.
  const aiSuggestion = aiDraft?.chat === chatKey ? aiDraft.suggestion : null;
  const setAiSuggestion = (suggestion: TelegramReplySuggestion | null) =>
    setAiDraft(suggestion ? { chat: chatKey, suggestion } : null);
  const chatMode = aiAccess?.enabled ? chatAiMode(aiAccess, accountId, chatId) : "off";
  const chatAiAllowed = chatMode !== "off";
  const everyoneCovers =
    chatMode === "off" &&
    !!selectedChat &&
    coveredByEveryone(aiAccess, accountId, chatId, selectedChat.kind);
  const setChatMode = (mode: TelegramChatAiMode) => {
    if (!accountId || !chatId) return;
    void setTelegramChatAiMode(accountId, chatId, mode)
      .then(setAiAccess)
      .catch((next: unknown) =>
        setError(typeof next === "string" ? next : t("The setting could not be saved.")),
      );
  };
  const suggestReply = () => {
    if (!accountId || !chatId) return;
    setAiBusy(true);
    setError("");
    void suggestTelegramReply(accountId, chatId)
      .then(setAiSuggestion)
      .catch((next: unknown) =>
        setError(typeof next === "string" ? next : t("AI request could not be completed.")),
      )
      .finally(() => setAiBusy(false));
  };
  const send = (text?: string) => {
    const body = (text ?? draft).trim();
    if (!accountId || !chatId || !body) return;
    // Show the message at once; Telegram's echo (live event or history
    // refresh) replaces it. A failed send stays visible as "Not sent".
    const localId = `local-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    setPending((current) => [
      ...current,
      { local_id: localId, chat_id: chatId, text: body, sent_at_ms: Date.now(), state: "sending" },
    ]);
    if (text === undefined) setDraft("");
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
        setError(typeof next === "string" ? next : t("Telegram message was not sent."));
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
                t("Telegram client readiness is unavailable.")}{" "}
              <button className="link-button" onClick={() => onNavigate("accounts")}>
                {t("Open Accounts")}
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
            title={t("No authorized Telegram accounts")}
            body={t("Connect an account in Accounts before opening its chats. Synthetic fixtures are available only in Developer Tools.")}
            action={t("Open Accounts")}
            onAction={() => onNavigate("accounts")}
          />
        </div>
      )}
      {telegramStatus?.authorization_ready && accounts.length > 0 && (
        <div className="chat-layout">
          <section className="chat-list-pane" aria-label={t("Telegram chats")}>
            <div className="account-strip" role="tablist" aria-label={t("Telegram accounts")}>
              {accounts.map((account) => (
                <button
                  role="tab"
                  aria-selected={account.account_id === accountId}
                  aria-label={t("{label} · Telegram · connected", { label: account.label })}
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
                title={t("Add Telegram account")}
                aria-label={t("Add Telegram account")}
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
                placeholder={t("Search chats")}
                aria-label={t("Search Telegram chats")}
              />
            </div>
            <div className="chat-rows">
              {loading && chats.length === 0 && <p className="empty-copy">{t("Loading chats…")}</p>}
              {!loading && chats.length === 0 && <p className="empty-copy">{t("No chats found.")}</p>}
              {chats.map((chat) => (
                <button
                  className={`chat-row${chat.chat_id === chatId ? " is-selected" : ""}`}
                  // Chat automation is default-deny and no per-chat policy is
                  // exposed to the UI yet, so every conversation shows "muted".
                  data-status="disconnected"
                  title={t("Automation off for this chat")}
                  key={chat.chat_id}
                  onClick={() => setChatId(chat.chat_id)}
                >
                  <ChatAvatar chat={chat} />
                  <span className="chat-row-text">
                    <span className="chat-row-top">
                      <strong>{chat.title}</strong>
                      {chat.unread_count > 0 && (
                        <span className="chat-row-unread" aria-label={t("{count} unread", { count: chat.unread_count })}>
                          {chat.unread_count}
                        </span>
                      )}
                    </span>
                    <small>{t(chatKindLabel(chat.kind))}</small>
                  </span>
                </button>
              ))}
            </div>
          </section>
          <section className="conversation-pane">
            {selectedChat ? (
              <>
                <header className="conversation-header">
                  <ChatAvatar chat={selectedChat} />
                  <div className="conversation-title">
                    <h3>{selectedChat.title}</h3>
                    <span>
                      {t(chatKindLabel(selectedChat.kind))}
                      {selectedChat.unread_count > 0
                        ? ` · ${t("{count} unread", { count: selectedChat.unread_count })}`
                        : ` · ${t("live Telegram data")}`}
                    </span>
                  </div>
                  {aiAccess?.enabled && (
                    <div className="chat-ai-mode" role="group" aria-label={t("AI in this chat")}>
                      {CHAT_AI_MODES.map((option) => (
                        <button
                          key={option.mode}
                          className={chatMode === option.mode ? `is-selected is-${option.mode}` : undefined}
                          aria-pressed={chatMode === option.mode}
                          disabled={
                            option.mode === "auto" &&
                            selectedChat.kind !== "direct" &&
                            selectedChat.kind !== "group"
                          }
                          title={
                            option.mode === "auto" &&
                            selectedChat.kind !== "direct" &&
                            selectedChat.kind !== "group"
                              ? t("Automatic replies are available in one-to-one chats and in groups you own or administer.")
                              : option.mode === "auto" && selectedChat.kind === "group"
                                ? t("Only in groups you own or administer. AI answers only when someone mentions you or replies to your message.")
                                : t(option.hint)
                          }
                          onClick={() => setChatMode(option.mode)}
                        >
                          {t(option.label)}
                        </button>
                      ))}
                    </div>
                  )}
                  <button
                    className="icon-button"
                    title={t(CHATS_ABOUT)}
                    aria-label={t("About this chat workspace")}
                  >
                    <Info size={16} />
                  </button>
                </header>
                <div className="message-list" ref={messageListRef} onScroll={trackPinned}>
                  {shownMessages.length === 0 && (
                    <p className="empty-copy">{t("No messages in this chat.")}</p>
                  )}
                  {shownMessages.map((message) => (
                    <MessageBubble
                      key={message.message_id}
                      accountId={accountId}
                      message={message}
                      variant={bubbleVariant(message)}
                      onReply={() => setReplyTo(message)}
                      onDismiss={() => dismissPending(message.message_id)}
                    />
                  ))}
                </div>
                {chatMode === "auto" && (
                  <div className={`auto-reply-banner${aiAccess?.auto_reply.enabled ? "" : " is-idle"}`}>
                    <Bot size={14} aria-hidden="true" />
                    {aiAccess?.auto_reply.enabled
                      ? t("AI replies in this chat on your behalf after {seconds} s of quiet.", {
                          seconds: aiAccess.auto_reply.delay_seconds,
                        })
                      : t("This chat is set to Auto, but automatic replies are turned off on the AI Models page.")}
                    {selectedChat.kind === "group" && (
                      <span className="auto-reply-group-note">
                        {t("In this group AI answers only messages that mention you or reply to you, as a reply to that message. Members' recent messages are sent to the AI provider.")}
                      </span>
                    )}
                  </div>
                )}
                {everyoneCovers && (
                  <div className="auto-reply-banner">
                    <Bot size={14} aria-hidden="true" />
                    {t("\"Reply to everyone\" is on: AI replies to this person on your behalf after {seconds} s unless you read the message first. Choose Off to stop it for this chat.", {
                      seconds: aiAccess?.auto_reply.delay_seconds ?? 0,
                    })}
                  </div>
                )}
                {(chatMode === "auto" || everyoneCovers) && (
                  <ChatAiNotePanel key={chatKey} accountId={accountId} chatId={chatId} />
                )}
                {replyTo && (
                  <div className="reply-banner">
                    {t("Replying to")} <strong>{replyTo.text.slice(0, 80)}</strong>
                    <button className="icon-button" onClick={() => setReplyTo(null)} aria-label={t("Cancel reply")}><X size={14} /></button>
                  </div>
                )}
                {aiSuggestion && (
                  <AiSuggestionPanel
                    suggestion={aiSuggestion}
                    onSend={() => {
                      send(aiSuggestion.text);
                      setAiSuggestion(null);
                    }}
                    onEdit={() => {
                      setDraft(aiSuggestion.text);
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
                    placeholder={t("Write a Telegram message")}
                    aria-label={t("Telegram message")}
                    disabled={loading}
                  />
                  <Button
                    variant="accent-outline"
                    icon={aiBusy ? <RefreshCw size={15} className="spin" /> : <Sparkles size={15} />}
                    disabled={!chatAiAllowed || aiBusy || loading}
                    onClick={suggestReply}
                    title={
                      chatAiAllowed
                        ? t("Sends the last 30 messages of this chat to your AI connection and shows a draft.")
                        : t(AI_TELEGRAM_DISABLED)
                    }
                  >
                    {aiBusy ? t("Thinking…") : t("Suggest AI reply")}
                  </Button>
                  <Button onClick={() => send()} disabled={loading || !draft.trim()} icon={<Send size={15} />}>
                    {t("Send")}
                  </Button>
                </div>
              </>
            ) : (
              <EmptyState icon={<MessageSquare size={24} />} title={t("Select a chat")} body={t("Choose a Telegram conversation to load its message history.")} />
            )}
          </section>
        </div>
      )}
    </div>
  );
}

const CHATS_ABOUT =
  "A native Telegram client workspace backed by the authorized TDLib account. Message content goes to an AI provider only for chats you allow, and only when you ask for a suggestion.";
const CHAT_AI_MODES: { mode: TelegramChatAiMode; label: MessageKey; hint: MessageKey }[] = [
  { mode: "off", label: "Off", hint: "AI does not read this chat." },
  { mode: "suggest", label: "Suggest", hint: "AI reads this chat only when you ask for a suggestion." },
  { mode: "auto", label: "Auto", hint: "AI replies in this chat on your behalf." },
];

const AI_TELEGRAM_DISABLED =
  "AI is off for this chat. Turn on AI access on the AI Models page, then allow this chat.";

function chatKindLabel(kind: TelegramClientChat["kind"]) {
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

/** Chat profile photo ("cover"). Shows the inline minithumbnail at once,
 * loads the small photo when the row scrolls into view, and falls back to
 * the title initial when there is no photo or it cannot be loaded. */
function ChatAvatar({ chat }: { chat: TelegramClientChat }) {
  const [ref, visible] = useNearViewport<HTMLSpanElement>();
  const photo = chat.photo ?? null;
  const key = `chat-photo:${chat.account_id}:${chat.chat_id}:${photo?.unique_id ?? "current"}`;
  const [failedKey, setFailedKey] = useState<string | null>(null);
  const [loadedKey, setLoadedKey] = useState<string | null>(null);
  const enabled = Boolean(photo) && visible && failedKey !== key;

  useEffect(() => {
    if (!enabled || telegramMediaUrls.peek(key)) return;
    let active = true;
    telegramMediaUrls
      .load(key, "image/jpeg", () => getTelegramChatPhoto(chat.account_id, chat.chat_id))
      .then(() => {
        if (active) setLoadedKey(key);
      })
      .catch(() => {
        if (active) setFailedKey(key);
      });
    return () => {
      active = false;
    };
  }, [enabled, key, chat.account_id, chat.chat_id]);

  const url = photo && (loadedKey === key || visible) ? telegramMediaUrls.peek(key) : null;
  const thumbnail = photo?.minithumbnail?.jpeg_base64;
  const preview =
    !url && thumbnail && /^[A-Za-z0-9+/]+={0,2}$/.test(thumbnail)
      ? `data:image/jpeg;base64,${thumbnail}`
      : null;
  return (
    <span
      ref={ref}
      className={`chat-avatar${chat.kind === "direct" ? " is-round" : " is-squircle"}${url || preview ? " has-photo" : ""}`}
      aria-hidden="true"
    >
      {url ? (
        <img src={url} alt="" draggable={false} />
      ) : preview ? (
        <img src={preview} alt="" className="is-preview" draggable={false} />
      ) : (
        chat.title.slice(0, 1).toUpperCase()
      )}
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
  accountId,
  message,
  variant,
  onReply,
  onDismiss,
}: {
  accountId: string;
  message: DisplayTelegramMessage;
  variant: BubbleVariant;
  onReply: () => void;
  onDismiss: () => void;
}) {
  const { t, tx } = useI18n();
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
          {message.kind !== "text" ? ` · ${tx(message.kind.replaceAll("_", " "))}` : ""}
        </small>
      )}
      <MessageMedia
        presentation={presentation}
        mediaName={message.media_name}
        source={{ accountId, chatId: message.chat_id, messageId: message.message_id }}
      />
      {showText && <p>{message.text}</p>}
      {presentation.type === "none" && message.media_name && <small>{message.media_name}</small>}
      {local === "sending" && <small className="message-local-state">{t("Sending…")}</small>}
      {local === "failed" && (
        <small className="message-local-state" data-status="error">
          {t("Not sent")} ·{" "}
          <button className="message-reply" onClick={onDismiss}>
            {t("Dismiss")}
          </button>
        </small>
      )}
      {!local && (
        <button className="message-reply" onClick={onReply}>
          {t("Reply")}
        </button>
      )}
    </article>
  );
}

/** Inline media for a chat bubble. Renders only metadata TDLib delivered with
 * the message; nothing here downloads a file. */
type MediaSource = { accountId: string; chatId: string; messageId: string };
type MediaLoadState = "idle" | "loading" | "ready" | "error";

/** Loads one message's media into an object URL. `enabled` gates the request:
 * photos enable it once visible, audio only when the user presses play. */
function useMediaUrl(source: MediaSource, type: string, enabled: boolean) {
  const { accountId, chatId, messageId } = source;
  const key = mediaKey(accountId, chatId, messageId);
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState<{
    key: string;
    attempt: number;
    url: string | null;
  } | null>(null);

  useEffect(() => {
    if (!enabled || telegramMediaUrls.peek(key)) return;
    let active = true;
    telegramMediaUrls
      .load(key, type, () => getTelegramMessageMedia(accountId, chatId, messageId))
      .then((url) => {
        if (active) setResult({ key, attempt, url });
      })
      .catch(() => {
        if (active) setResult({ key, attempt, url: null });
      });
    return () => {
      active = false;
    };
  }, [enabled, key, type, attempt, accountId, chatId, messageId]);

  const current = result?.key === key && result.attempt === attempt ? result : null;
  const url = telegramMediaUrls.peek(key) ?? current?.url ?? null;
  const state: MediaLoadState = url
    ? "ready"
    : current
      ? "error"
      : enabled
        ? "loading"
        : "idle";
  return { url, state, retry: () => setAttempt((value) => value + 1) };
}

/** True once the element has scrolled into (or near) the viewport. */
function useNearViewport<T extends Element>(): [RefObject<T | null>, boolean] {
  const ref = useRef<T | null>(null);
  const [visible, setVisible] = useState(() => typeof IntersectionObserver === "undefined");
  useEffect(() => {
    if (visible || !ref.current) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "300px" },
    );
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [visible]);
  return [ref, visible];
}

/** Media for a chat bubble. Photos load automatically when visible, audio
 * loads on play, documents are saved through a native dialog, and video
 * kinds stay labeled placeholders. */
function MessageMedia({
  presentation,
  mediaName,
  source,
}: {
  presentation: MediaPresentation;
  mediaName: string | null;
  source: MediaSource;
}) {
  const { tx } = useI18n();
  if (presentation.type === "none") return null;
  if (presentation.type === "placeholder") {
    return (
      <small className="message-media-placeholder">
        {presentation.label.split(" · ").map((part) => tx(part)).join(" · ")}
      </small>
    );
  }
  if (presentation.type === "photo") {
    return <PhotoMedia media={presentation.media} source={source} />;
  }
  if (presentation.type === "document") {
    return <DocumentMedia media={presentation.media} name={presentation.name} source={source} />;
  }
  return (
    <AudioMedia
      media={presentation.media}
      voice={presentation.voice}
      mediaName={mediaName}
      source={source}
    />
  );
}

function PhotoMedia({ media, source }: { media: TelegramMedia; source: MediaSource }) {
  const { t } = useI18n();
  const [ref, visible] = useNearViewport<HTMLElement>();
  const { url, state, retry } = useMediaUrl(source, mediaBlobType("photo", null), visible);
  const [viewing, setViewing] = useState(false);
  const size = fitWithin(media.width, media.height);
  const preview = minithumbnailSrc(media);
  return (
    <figure
      ref={ref}
      className={`message-photo${url ? " is-loaded" : ""}`}
      style={{ width: size.width, height: size.height }}
    >
      {url ? (
        <button
          className="message-photo-open"
          onClick={() => setViewing(true)}
          aria-label={t("Open photo")}
        >
          <img src={url} alt={t("Photo")} draggable={false} />
        </button>
      ) : preview ? (
        <img src={preview} alt="" aria-hidden="true" draggable={false} />
      ) : (
        <span className="message-photo-empty" aria-hidden="true" />
      )}
      {state === "loading" && (
        <span className="message-photo-status" role="status" aria-label={t("Loading photo…")}>
          <RefreshCw size={16} className="spin" aria-hidden="true" />
        </span>
      )}
      {state === "error" && (
        <button className="message-photo-status is-error" onClick={retry}>
          <RotateCcw size={14} aria-hidden="true" /> {t("Photo could not be loaded. Retry")}
        </button>
      )}
      {!url && (
        <figcaption>
          {t("Photo")}
          {media.file?.size_bytes != null ? ` · ${formatBytes(media.file.size_bytes)}` : ""}
        </figcaption>
      )}
      {viewing && url && <PhotoViewer url={url} onClose={() => setViewing(false)} />}
    </figure>
  );
}

function PhotoViewer({ url, onClose }: { url: string; onClose: () => void }) {
  const { t } = useI18n();
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  // Rendered into <body> so the overlay sits above the sidebar's stacking
  // context; the theme class is copied so colours still follow the app.
  return createPortal(
    <div className="photo-viewer" role="dialog" aria-modal="true" aria-label={t("Photo")} onClick={onClose}>
      <button className="photo-viewer-close" onClick={onClose} aria-label={t("Close")}>
        <X size={18} />
      </button>
      <img src={url} alt={t("Photo")} onClick={(event) => event.stopPropagation()} />
    </div>,
    document.body,
  );
}

function AudioMedia({
  media,
  voice,
  mediaName,
  source,
}: {
  media: TelegramMedia;
  voice: boolean;
  mediaName: string | null;
  source: MediaSource;
}) {
  const { t } = useI18n();
  const [requested, setRequested] = useState(false);
  const { url, state, retry } = useMediaUrl(
    source,
    mediaBlobType(voice ? "voice" : "audio", media.mime_type),
    requested,
  );
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playing, setPlaying] = useState(false);
  const [position, setPosition] = useState(0);
  const [duration, setDuration] = useState<number | null>(media.duration_seconds);
  const [playbackError, setPlaybackError] = useState(false);
  const autoplay = useRef(false);

  useEffect(() => {
    const audio = audioRef.current;
    if (!url || !audio || !autoplay.current) return;
    autoplay.current = false;
    audio.play().catch(() => setPlaybackError(true));
  }, [url]);

  const toggle = () => {
    setPlaybackError(false);
    const audio = audioRef.current;
    if (!url) {
      autoplay.current = true;
      if (state === "error") retry();
      setRequested(true);
      return;
    }
    if (!audio) return;
    if (audio.paused) {
      audio.play().catch(() => setPlaybackError(true));
    } else {
      audio.pause();
    }
  };

  const seek = (event: ReactMouseEvent<HTMLElement>) => {
    const audio = audioRef.current;
    if (!audio || !url || !duration) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    audio.currentTime = ratio * duration;
    setPosition(audio.currentTime);
  };

  const bars = waveformBars(media.waveform);
  const progress = playbackProgress(position, duration ?? 0);
  const title = voice
    ? t("Voice message")
    : [media.performer, media.title].filter(Boolean).join(" — ") || mediaName || t("Audio");
  const loading = requested && state === "loading";
  return (
    <div className="message-audio" role="group" aria-label={title}>
      <button
        className="message-audio-play"
        onClick={toggle}
        disabled={loading}
        aria-label={playing ? t("Pause") : t("Play")}
        title={playing ? t("Pause") : t("Play")}
      >
        {loading ? (
          <RefreshCw size={14} className="spin" aria-hidden="true" />
        ) : playing ? (
          <Pause size={14} aria-hidden="true" />
        ) : (
          <Play size={14} aria-hidden="true" />
        )}
      </button>
      <div className="message-audio-body">
        {voice && bars.length > 0 ? (
          <span className="message-audio-wave" aria-hidden="true" onClick={seek}>
            {bars.map((height, index) => (
              <i
                key={index}
                className={(index + 0.5) / bars.length <= progress ? "is-played" : undefined}
                style={{ height: `${Math.round(height * 100)}%` }}
              />
            ))}
          </span>
        ) : (
          <>
            {!voice && <span className="message-audio-title">{title}</span>}
            <span className="message-audio-track" aria-hidden="true" onClick={seek}>
              <i style={{ width: `${Math.round(progress * 100)}%` }} />
            </span>
          </>
        )}
        <small className="mono">
          {playing || position > 0
            ? `${formatDuration(position)} / ${duration != null ? formatDuration(duration) : "--:--"}`
            : duration != null
              ? formatDuration(duration)
              : "--:--"}
          {media.file?.size_bytes != null ? ` · ${formatBytes(media.file.size_bytes)}` : ""}
        </small>
        {state === "error" && (
          <small className="warning-text">{t("Audio could not be loaded. Press play to retry.")}</small>
        )}
        {playbackError && (
          <small className="warning-text">{t("This audio format cannot be played on this system.")}</small>
        )}
      </div>
      {url && (
        <audio
          ref={audioRef}
          src={url}
          preload="metadata"
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={() => {
            setPlaying(false);
            setPosition(0);
          }}
          onTimeUpdate={(event) => setPosition(event.currentTarget.currentTime)}
          onLoadedMetadata={(event) => {
            const next = event.currentTarget.duration;
            if (Number.isFinite(next) && next > 0) setDuration(next);
          }}
          onError={() => setPlaybackError(true)}
        />
      )}
    </div>
  );
}

function DocumentMedia({
  media,
  name,
  source,
}: {
  media: TelegramMedia;
  name: string;
  source: MediaSource;
}) {
  const { t, tx } = useI18n();
  const [state, setState] = useState<"idle" | "saving" | "saved" | "error">("idle");
  const [error, setError] = useState("");
  const save = () => {
    setState("saving");
    setError("");
    void saveTelegramDocument(source.accountId, source.chatId, source.messageId)
      .then((saved) => setState(saved ? "saved" : "idle"))
      .catch((reason: unknown) => {
        setState("error");
        setError(typeof reason === "string" ? reason : t("The document could not be saved."));
      });
  };
  return (
    <div className="message-document">
      <span className="message-document-icon" aria-hidden="true">
        <FileText size={18} />
      </span>
      <div className="message-document-body">
        <strong title={name}>{tx(name)}</strong>
        <small className="mono">
          {media.file?.size_bytes != null ? formatBytes(media.file.size_bytes) : t("Document")}
          {state === "saved" ? ` · ${t("Saved")}` : ""}
        </small>
        {state === "error" && <small className="warning-text">{error}</small>}
      </div>
      <button
        className="message-document-save"
        onClick={save}
        disabled={state === "saving"}
        aria-label={t("Save document")}
        title={t("Save document")}
      >
        {state === "saving" ? (
          <RefreshCw size={14} className="spin" aria-hidden="true" />
        ) : state === "saved" ? (
          <Check size={14} aria-hidden="true" />
        ) : (
          <Download size={14} aria-hidden="true" />
        )}
      </button>
    </div>
  );
}

const MAX_CHAT_NOTE_CHARS = 1_000;

/** The owner's private note about the person in an Auto chat (ADR-0030). */
function ChatAiNotePanel({ accountId, chatId }: { accountId: string; chatId: string }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [saved, setSaved] = useState("");
  const [draft, setDraft] = useState("");
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    void getTelegramChatAiNote(accountId, chatId)
      .then((note) => {
        if (!active) return;
        setSaved(note);
        setDraft(note);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [accountId, chatId]);

  const save = () => {
    setBusy(true);
    setStatus("");
    void setTelegramChatAiNote(accountId, chatId, draft)
      .then((note) => {
        setSaved(note);
        setDraft(note);
        setStatus(t("Note saved."));
      })
      .catch((reason: unknown) =>
        setStatus(typeof reason === "string" ? reason : t("The note could not be saved.")),
      )
      .finally(() => setBusy(false));
  };

  return (
    <div className="chat-ai-note">
      <button className="chat-ai-note-toggle" aria-expanded={open} onClick={() => setOpen((value) => !value)}>
        <ChevronDown size={14} className={open ? "is-open" : undefined} aria-hidden="true" />
        {t("About this person (for AI)")}
        {saved && !open && <span className="chat-ai-note-preview">{saved}</span>}
      </button>
      {open && (
        <div className="chat-ai-note-body">
          <textarea
            className="ui-input"
            rows={3}
            value={draft}
            maxLength={MAX_CHAT_NOTE_CHARS}
            placeholder={t("For example: classmate from school, we talk informally, he likes football.")}
            aria-label={t("About this person (for AI)")}
            onChange={(event) => {
              setStatus("");
              setDraft(event.target.value);
            }}
          />
          <div className="control-row">
            <Button disabled={busy || draft.trim() === saved} onClick={save}>
              {busy ? t("Working…") : t("Save note")}
            </Button>
            <InfoTip text={t("Only you see this note. It is kept in encrypted storage and sent to the AI provider with automatic replies in this chat, together with the last 15 messages.")} />
            {status && <span role="status" className="inline-message">{status}</span>}
          </div>
        </div>
      )}
    </div>
  );
}

function AiSuggestionPanel({
  suggestion,
  onSend,
  onEdit,
  onReject,
}: {
  suggestion: TelegramReplySuggestion;
  onSend: () => void;
  onEdit: () => void;
  onReject: () => void;
}) {
  const { t } = useI18n();
  return (
    <section className="ai-suggestion" aria-label={t("AI suggested reply awaiting approval")}>
      <span className="ai-disclosure">
        <Sparkles size={12} aria-hidden="true" /> {t("AI suggested reply")}
        <small>
          {" · "}
          {t("{label} · {model} · read {count} messages", {
            label: suggestion.connection_label,
            model: suggestion.model,
            count: suggestion.context_messages,
          })}
        </small>
      </span>
      <p>{suggestion.text}</p>
      <div className="ai-suggestion-actions">
        <Button onClick={onSend}>{t("Send")}</Button>
        <Button variant="accent-outline" onClick={onEdit}>
          {t("Edit")}
        </Button>
        <Button variant="ghost" onClick={onReject}>
          {t("Reject")}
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
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Telegram authorization")}
        title={t("Connect Telegram to WALL-E")}
        description={t("Authorize your own Telegram account inside WALL-E. WALL-E is a third-party client; it does not copy sessions from Telegram or another application.")}
        action={
          <Button
            variant="ghost"
            icon={<ArrowRight size={16} />}
            onClick={onBack}
          >
            {t("Back to accounts")}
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
function TasksPage() {
  const { t } = useI18n();
  const [tab, setTab] = useState<(typeof TASK_PAGE_TABS)[number]["id"]>("tasks");
  return (
    <>
      <PageHeader
        eyebrow={t("Tasks")}
        title={t("Scheduled automation")}
        description={t("Create reminders, standalone AI requests, and synthetic messenger actions that run inside the existing local runtime.")}
      />
      <div className="page-tabs" role="tablist" aria-label={t("Tasks")}>
        {TASK_PAGE_TABS.map((item) => (
          <button
            key={item.id}
            role="tab"
            aria-selected={tab === item.id}
            className={tab === item.id ? "is-selected" : ""}
            onClick={() => setTab(item.id)}
          >
            {t(item.label)}
          </button>
        ))}
      </div>
      {tab === "tasks" && <TasksPanel />}
      {tab === "check_ins" && <CheckInsPanel />}
      {tab === "conversations" && <MissionsPanel />}
    </>
  );
}
const TASK_PAGE_TABS = [
  { id: "tasks", label: "Scheduled tasks" },
  { id: "check_ins", label: "Assignment results" },
  { id: "conversations", label: "AI conversations" },
] as const;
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
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Automation")}
        title={t("Runtime controls")}
        description={t("Pause, resume, or stop local automation. Every control is reversible except an in-flight external operation, which is never retried automatically when its outcome is ambiguous.")}
      />
      <RuntimeCard
        status={status}
        settings={settings}
        updateSetting={updateSetting}
        updateStatus={updateStatus}
      />
      <section className="section-block">
        <SectionHeading
          eyebrow={t("Operational behavior")}
          title={t("What WALL-E does in the background")}
        />
        <div className="feature-grid">
          <Feature
            icon={<RefreshCw size={19} />}
            title={t("Safe restart recovery")}
            body={t("The existing runtime resumes persisted tasks and marks unfinished work according to its recovery rules.")}
          />
          <Feature
            icon={<Power size={19} />}
            title={t("Emergency stop")}
            body={t("The kill switch blocks new automation dispatch and must be explicitly reset before work resumes.")}
          />
          <Feature
            icon={<WifiOff size={19} />}
            title={t("No detached work")}
            body={t("Background work is owned by the runtime and follows its cancellation and graceful shutdown path.")}
          />
        </div>
      </section>
    </>
  );
}
function WorkflowsPage() {
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Workflows")}
        title={t("Workflow builder")}
        description={t("Compose conditional automations when the workflow editor is ready.")}
      />
      <EmptyState
        icon={<Network size={24} />}
        title={t("Workflow editor is not enabled yet")}
        body={t("The current MVP provides persistent Tasks with safe local actions. This page is reserved for conditional workflow composition.")}
        action={t("Create a task")}
      />
    </>
  );
}
function ActivityPage({ status }: { status: RuntimeStatus }) {
  const { t, tx } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Activity")}
        title={t("Runtime activity")}
        description={t("A transparent view of what the local runtime is doing.")}
      />
      <div className="activity-grid">
        <section className="panel">
          <SectionHeading eyebrow={t("Current state")} title={t("Runtime health")} />
          <div className="health-row">
            <span
              className={`health-indicator ${status.background_active ? "is-ready" : "is-muted"}`}
            />
            <div>
              <strong>
                {status.background_active
                  ? t("Background runtime active")
                  : t("Background runtime inactive")}
              </strong>
              <p>
                {tx(status.runtime_state.replaceAll("_", " "))} · {status.message}
              </p>
            </div>
          </div>
          <div className="detail-list">
            <Detail
              label={t("Automation")}
              value={status.automation_paused ? t("Paused") : t("Ready")}
            />
            <Detail
              label={t("Emergency stop")}
              value={status.emergency_stop ? t("Enabled") : t("Clear")}
            />
            <Detail
              label={t("Notifications")}
              value={status.notifications_enabled ? t("Enabled") : t("Disabled")}
            />
          </div>
        </section>
        <EmptyState
          icon={<Activity size={24} />}
          title={t("No activity events yet")}
          body={t("Event history will appear here as the runtime records task and connection activity. The current backend does not fabricate events.")}
        />
      </div>
    </>
  );
}
const THEME_OPTIONS = [
  { id: "dark", label: "Dark" },
  { id: "light", label: "Light blue" },
  { id: "mint", label: "Light green" },
] as const satisfies readonly { id: Theme; label: MessageKey }[];

/** The global shortcut that opens the assistant (ADR-0039 amendment 1). */
function ShortcutSetting({
  settings,
  onSaved,
}: {
  settings: RuntimeSettings;
  onSaved: (next: RuntimeSettings) => void;
}) {
  const { t, tx } = useI18n();
  const [value, setValue] = useState(settings.assistant_shortcut ?? "");
  const [message, setMessage] = useState("");
  const save = () => {
    setMessage("");
    void setRuntimeSettings({ ...settings, assistant_shortcut: value.trim() })
      .then((next) => {
        onSaved(next);
        setMessage(t("Saved."));
      })
      .catch((reason: unknown) =>
        setMessage(typeof reason === "string" ? tx(reason) : t("The action failed.")),
      );
  };
  return (
    <section className="panel">
      <SectionHeading
        eyebrow={t("Assistant")}
        title={t("Shortcut that opens the assistant")}
        info={t("Works from any program while WALL-E runs, for example Ctrl+Space or Ctrl+Shift+A. Leave it empty to turn it off. Some desktops (pure Wayland) do not allow global shortcuts; the tray item still works.")}
      />
      <div className="control-row">
        <input
          className="ui-input"
          value={value}
          placeholder="Ctrl+Space"
          aria-label={t("Shortcut that opens the assistant")}
          onChange={(event) => setValue(event.target.value)}
        />
        <Button variant="secondary" onClick={save}>
          {t("Save")}
        </Button>
      </div>
      {message && <p className="inline-message muted">{message}</p>}
    </section>
  );
}

function SettingsPage({
  settings,
  updateSetting,
  onSettingsSaved,
  status,
  updateStatus,
  theme,
  setTheme,
  language,
  setLanguage,
}: {
  settings: RuntimeSettings;
  updateSetting: (next: RuntimeSettings) => void;
  onSettingsSaved: (next: RuntimeSettings) => void;
  status: RuntimeStatus;
  updateStatus: (command: RuntimeCommand) => void;
  theme: Theme;
  setTheme: (theme: Theme) => void;
  language: Language;
  setLanguage: (language: Language) => void;
}) {
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Settings")}
        title={t("Workspace preferences")}
        description={t("Control how WALL-E starts, stays available, and presents itself on this device.")}
      />
      <section className="settings-grid">
        <section className="panel">
          <SectionHeading eyebrow={t("Appearance")} title={t("Theme")} />
          <div className="theme-choice-grid has-three">
            {THEME_OPTIONS.map((option) => (
              <button
                key={option.id}
                className={`theme-choice ${theme === option.id ? "is-selected" : ""}`}
                aria-pressed={theme === option.id}
                onClick={() => setTheme(option.id)}
              >
                <span className={`theme-swatch is-${option.id}`} aria-hidden="true" />
                <span>{t(option.label)}</span>
                {theme === option.id && <Check size={16} />}
              </button>
            ))}
          </div>
        </section>
        <section className="panel">
          <SectionHeading
            eyebrow={t("Language")}
            title={t("Interface language")}
            info={t("Choose the language used across the WALL-E interface.")}
          />
          <div className="theme-choice-grid language-choice-grid">
            {LANGUAGES.map((option) => (
              <button
                key={option.id}
                className={`theme-choice ${language === option.id ? "is-selected" : ""}`}
                aria-pressed={language === option.id}
                lang={option.id}
                onClick={() => setLanguage(option.id)}
              >
                <Languages size={19} />
                <span>{option.nativeName}</span>
                {language === option.id && <Check size={16} />}
              </button>
            ))}
          </div>
        </section>
        <section className="panel">
          <SectionHeading eyebrow={t("Runtime")} title={t("Startup and notifications")} />
          <div className="toggle-stack">
            <Toggle
              label={t("Start with my user session")}
          info={t("Starts WALL-E automatically when you log in to the computer.")}
              checked={settings.autostart_enabled}
              onChange={(checked) =>
                updateSetting({ ...settings, autostart_enabled: checked })
              }
            />
            <Toggle
              label={t("Close the window to tray")}
          info={t("Closing the window keeps WALL-E running in the tray, so automatic replies and tasks continue. Quit from the tray menu.")}
              checked={settings.close_to_tray}
              onChange={(checked) =>
                updateSetting({ ...settings, close_to_tray: checked })
              }
            />
            <Toggle
              label={t("Show status notifications")}
          info={t("Shows desktop notifications from WALL-E, for example about automatic replies and conversation tasks.")}
              checked={settings.notifications_enabled}
              onChange={(checked) =>
                updateSetting({ ...settings, notifications_enabled: checked })
              }
            />
          </div>
        </section>
        <ShortcutSetting
          key={settings.assistant_shortcut ?? ""}
          settings={settings}
          onSaved={onSettingsSaved}
        />
      </section>
      <section className="panel danger-panel">
        <SectionHeading
          eyebrow={t("Safety")}
          title={t("Emergency controls")}
          info={t("Use the emergency stop when you need to prevent new automation dispatch immediately.")}
        />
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
          {status.emergency_stop ? t("Reset emergency stop") : t("Emergency stop")}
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
  const { t } = useI18n();
  return (
    <>
      <PageHeader
        eyebrow={t("Developer Tools")}
        title={t("Diagnostics and synthetic fixtures")}
        description={t("Technical readiness checks and deterministic test data live here so the normal workspace stays focused.")}
      />
      <div className="notice-banner warning">
        <TriangleAlert size={18} />
        <span>
          {t("Everything in this section is synthetic or diagnostic. It never authorizes a real account by itself.")}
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
  const { t, tx } = useI18n();
  return (
    <section className="panel runtime-card">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">{t("Always Active runtime")}</span>
          <h2>
            {status.automation_paused
              ? t("Automation is paused")
              : status.emergency_stop
                ? t("Automation is stopped")
                : t("Automation is ready")}
          </h2>
          <p>
            {status.background_active
              ? t("The Rust supervisor is running in the background.")
              : t("The desktop runtime is not reporting an active supervisor.")}
          </p>
        </div>
        <span
          className={`state-badge ${status.emergency_stop ? "danger" : status.automation_paused ? "warning" : "success"}`}
        >
          {tx(status.runtime_state.replaceAll("_", " "))}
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
          {status.automation_paused ? t("Resume automation") : t("Pause automation")}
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
          {status.emergency_stop ? t("Reset emergency stop") : t("Emergency stop")}
        </Button>
      </div>
      <div className="toggle-grid">
        <Toggle
          label={t("Start with user session")}
          info={t("Starts WALL-E automatically when you log in to the computer.")}
          checked={settings.autostart_enabled}
          onChange={(checked) =>
            updateSetting({ ...settings, autostart_enabled: checked })
          }
        />
        <Toggle
          label={t("Close to tray")}
          info={t("Closing the window keeps WALL-E running in the tray, so automatic replies and tasks continue. Quit from the tray menu.")}
          checked={settings.close_to_tray}
          onChange={(checked) =>
            updateSetting({ ...settings, close_to_tray: checked })
          }
        />
        <Toggle
          label={t("Status notifications")}
          info={t("Shows desktop notifications from WALL-E, for example about automatic replies and conversation tasks.")}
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
  const { t, tx } = useI18n();
  return (
    <section className="panel platform-panel platform-telegram">
      <div className="panel-heading">
        <div className="platform-heading">
          <span className="platform-icon telegram">
            <Send size={20} />
          </span>
          <div>
            <span className="eyebrow">{t("Telegram · official TDLib")}</span>
            <h2>
              {t("Telegram account")}
              <InfoTip
                text={`${t("WALL-E presents TDLib's authorization state without impersonating Telegram or importing browser sessions.")} ${t("The authorization experience opens on its own page. Account status comes from TDLib.")}`}
              />
            </h2>
          </div>
        </div>
        <StateBadge
          value={
            status?.authenticated
              ? t("Connected")
              : status?.state
                ? tx(status.state.replaceAll("_", " "))
                : t("Status unavailable")
          }
        />
      </div>
      <div className="telegram-status-grid">
        <Detail
          label={t("Integration")}
          value={status?.integration?.replaceAll("_", " ") ?? t("official TDLib")}
        />
        <Detail label={t("Account")} value={status?.account ?? t("None connected")} />
        <Detail
          label={t("Authorization")}
          value={status?.authorization?.replaceAll("_", " ") ?? t("Disabled")}
        />
        <Detail
          label={t("Security gate")}
          value={status?.security_ready ? t("Ready") : t("Blocked by default")}
        />
      </div>
      <p className="platform-note">
        <ShieldCheck size={16} />
        {status?.authorization_blocked_reason ??
          t("The backend will report when the approved authorization session is ready.")}
      </p>
      <div className="control-row secondary-row">
        <Button icon={<Send size={15} />} onClick={onConnect}>
          {t("Connect Telegram")}
        </Button>
        <a
          className="button secondary"
          href="https://core.telegram.org/tdlib/getting-started"
          target="_blank"
          rel="noreferrer"
        >
          <ExternalLink size={15} /> {t("Read official TDLib authorization guidance")}
        </a>
      </div>
    </section>
  );
}
function TelegramDiagnostics({ status }: { status: TelegramStatus | null }) {
  const { t } = useI18n();
  return (
    <section className="panel diagnostic-panel">
      <SectionHeading eyebrow={t("Native readiness")} title={t("TDLib diagnostics")} />
      <div className="detail-grid">
        <Detail
          label={t("Build mode")}
          value={status?.debug_build ? "debug" : "release"}
        />
        <Detail
          label={t("Debug opt-in variable")}
          value={status?.authorization_opt_in_present ? "present" : "absent"}
        />
        <Detail
          label={t("Runtime state")}
          value={status?.state?.replaceAll("_", " ") ?? t("Unavailable")}
          status={statusTone(status?.state ?? "unavailable")}
        />
        <Detail
          label={t("Supervisor")}
          value={status?.supervisor_state?.replaceAll("_", " ") ?? t("Unavailable")}
          status={statusTone(status?.supervisor_state ?? "unavailable")}
        />
        <Detail
          label={t("Last init failure")}
          value={status?.last_initialization_failure_category ?? t("None")}
          mono
          status={status?.last_initialization_failure_category ? "error" : undefined}
        />
        <Detail
          label={t("Native transport")}
          value={
            status?.native_transport?.replaceAll("_", " ") ?? t("Unavailable")
          }
          status={statusTone(status?.native_transport ?? "unavailable")}
        />
        <Detail
          label={t("Native client")}
          value={status?.native_client?.replaceAll("_", " ") ?? t("Not checked")}
          status={statusTone(status?.native_client ?? "not checked")}
        />
        <Detail
          label={t("TDLib version")}
          value={status?.tdlib_version ?? t("Not verified")}
          mono
        />
        <Detail
          label={t("Authorization gate")}
          value={
            status?.authorization_enabled
              ? t("open (debug approval detected)")
              : t("closed (explicit approval required)")
          }
          status={status?.authorization_enabled ? "connected" : "disconnected"}
        />
        <Detail
          label={t("Application config")}
          value={status?.application_config?.replaceAll("_", " ") ?? t("Unavailable")}
          status={statusTone(status?.application_config ?? "unavailable")}
        />
        <Detail
          label={t("Credential vault")}
          value={
            status?.credential_vault?.replaceAll("_", " ") ?? t("Unavailable")
          }
          status={statusTone(status?.credential_vault ?? "unavailable")}
        />
        <Detail
          label={t("Protected storage")}
          value={
            status?.protected_storage?.replaceAll("_", " ") ?? t("Unavailable")
          }
          status={statusTone(status?.protected_storage ?? "unavailable")}
        />
      </div>
      <p className="panel-copy">
        {status?.message ??
          t("Telegram status is available only inside the desktop shell.")}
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
  const { t, tx } = useI18n();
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
            setMessage(tx(authorizationErrorMessage(next)));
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
  }, [status?.authorization_ready, account, statusRetry, tx]);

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
          setMessage(tx(authorizationErrorMessage(next)));
        }
      });
    return () => {
      active = false;
    };
  }, [authorization?.state, account, tx]);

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
    t("WALL-E could not read the Rust runtime readiness status. Open Developer Tools and restart the desktop runtime before trying again.");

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
        setMessage(tx(authorizationErrorMessage(next)));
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
          <span className="eyebrow">{t("WALL-E · third-party client")}</span>
          <h2>
            {t("Authorize Telegram securely")}
            <InfoTip text={t("Your approval happens here in WALL-E. Telegram remains the service you are connecting to.")} />
          </h2>
        </div>
      </div>
      <div
        className="authorization-methods"
        role="tablist"
        aria-label={t("Telegram authorization method")}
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
            <strong>{t("Scan QR code")}</strong>
            <small>{t("Recommended")}</small>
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
            <strong>{t("Phone number")}</strong>
            <small>{t("Use a verification code")}</small>
          </span>
        </button>
      </div>
      <div className="authorization-body">
        {view === "gate_disabled" && (
          <AuthorizationNotice
            id="telegram-auth-blocked"
            title={
              status
                ? t("Authorization is unavailable")
                : t("Authorization readiness is unavailable")
            }
            body={
              blockedReason
            }
            tone="warning"
          />
        )}
        {view === "loading" && (
          <AuthorizationNotice
            title={t("Checking Telegram")}
            body={t("Waiting for the current authorization state from the Rust runtime.")}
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
            label={t("Telegram authorization code")}
            value={code}
            setValue={setCode}
            button={t("Verify code")}
            disabled={loading || !code.trim()}
            onSubmit={() => run(() => submitTelegramCode(account, code))}
          />
        )}
        {view === "password" && (
          <AuthInput
            label={t("Two-step verification password")}
            value={password}
            setValue={setPassword}
            button={t("Verify password")}
            disabled={loading || !password}
            onSubmit={() =>
              run(() => submitTelegramPassword(account, password))
            }
            password
          />
        )}
        {view === "confirmation" && (
          <AuthorizationNotice
            title={t("Confirm on another device")}
            body={t("TDLib is waiting for approval from a Telegram session that is already signed in. Use the QR/link presented by the approved TDLib client when it is available.")}
            tone="loading"
          />
        )}
        {view === "additional_verification" && (
          <AuthorizationNotice
            title={t("Additional verification required")}
            body={
              authorization?.message ??
              t("Telegram requested an email verification step that this MVP does not collect. No account data was accepted.")
            }
            tone="warning"
          />
        )}
        {view === "ready" && (
          <>
            <AuthorizationNotice
              title={t("Telegram is connected")}
              body={t("TDLib confirmed authorization. WALL-E will not show chats or process messages until the corresponding product permissions are enabled.")}
              tone="success"
            />
            {visibleAccountInfo && (
              <div className="authorization-account-info" aria-label={t("Telegram account information")}>
                <strong>
                  {visibleAccountInfo.first_name} {visibleAccountInfo.last_name ?? ""}
                </strong>
                <span>
                  {visibleAccountInfo.username ? `@${visibleAccountInfo.username}` : t("Telegram account")}
                  {visibleAccountInfo.phone_number ? ` · ${visibleAccountInfo.phone_number}` : ""}
                </span>
              </div>
            )}
            <Button icon={<MessageSquare size={15} />} onClick={onOpenChats}>
              {t("Open Chats")}
            </Button>
          </>
        )}
        {view === "cancelled" && (
          <AuthorizationNotice
            title={t("Authorization cancelled")}
            body={t("The account-scoped session was closed without logging out. You can return to this flow and resume later.")}
            tone="neutral"
          />
        )}
        {view === "error" && (
          <>
            <AuthorizationNotice
              title={t("Authorization could not continue")}
              body={
                message ||
                authorization?.message ||
                t("The runtime reported a sanitized authorization error.")
              }
              tone="danger"
            />
            <Button variant="secondary" onClick={retryAuthorizationStatus} disabled={loading}>
              {t("Retry status")}
            </Button>
          </>
        )}
        {view === "unsupported" && (
          <AuthorizationNotice
            title={t("This authorization step is not available")}
            body={
              authorization?.message ??
              t("TDLib reported a state that this UI does not collect. The flow remains closed rather than guessing.")
            }
            tone="warning"
          />
        )}
      </div>
      {authorization?.initialization_stage && (
        <details className="authorization-diagnostics">
          <summary>{t("Initialization diagnostics")}</summary>
          <div className="detail-grid">
            <Detail label={t("Stage")} value={authorization.initialization_stage} mono />
            <Detail
              label={t("Correlation")}
              value={authorization.initialization_correlation_id ?? t("None")}
              mono
            />
            <Detail
              label={t("TDLib response type")}
              value={authorization.initialization_response_type ?? t("None")}
              mono
            />
            <Detail
              label={t("TDLib error code")}
              value={
                authorization.initialization_tdlib_error_code === null
                  ? t("None")
                  : String(authorization.initialization_tdlib_error_code)
              }
              mono
              emphasis
              status={
                authorization.initialization_tdlib_error_code === null ? undefined : "error"
              }
            />
            <Detail
              label={t("Error category")}
              value={authorization.initialization_error_category ?? t("None")}
              mono
              status={authorization.initialization_error_category ? "error" : undefined}
            />
            <Detail
              label={t("First auth state")}
              value={authorization.initialization_first_authorization_state ?? t("None")}
              mono
            />
            <Detail
              label={t("Next auth state")}
              value={authorization.initialization_next_authorization_state ?? t("None")}
              mono
              emphasis
              status={
                authorization.initialization_next_authorization_state
                  ? statusTone(authorization.initialization_next_authorization_state)
                  : undefined
              }
            />
            <Detail
              label={t("Elapsed")}
              value={
                authorization.initialization_elapsed_ms === null
                  ? t("None")
                  : t("{ms} ms", { ms: authorization.initialization_elapsed_ms })
              }
              mono
            />
            <Detail
              label={t("Managed client")}
              value={authorization.client_registered ? "registered" : t("not registered")}
              status={authorization.client_registered ? "connected" : "disconnected"}
            />
            <Detail
              label={t("Connection")}
              value={tx(authorization.connection_state.replaceAll("_", " "))}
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
              `${tx(authorizationStateLabel(state))} · ${tx(authorizationStateExplanation(state))}`
            }
          />
          {authorization &&
            ` · ${t("connection: {state}", { state: tx(authorization.connection_state.replaceAll("_", " ")) })}`}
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
            <X size={15} /> {t("Cancel")}
          </Button>
        )}
        {view === "ready" && (
          <Button
            variant="danger"
            disabled={loading}
            onClick={() => run(() => logoutTelegramAccount(account))}
          >
            <LogOut size={15} /> {t("Log out")}
          </Button>
        )}
        <span>
          <LockKeyhole size={14} /> {t("Secrets are handled by the Rust vault boundary.")}
        </span>
      </div>
    </section>
  );
}

function QrCodeDisplay({ link }: { link: string | null }) {
  const { t } = useI18n();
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
      <div className="qr-placeholder" aria-label={t("Non-scannable QR placeholder")}>
        <span>QR</span>
        <small>
          {t("Synthetic preview")}
          <br />
          {t("not scannable")}
        </small>
      </div>
    );
  }

  return (
    <div className="qr-placeholder qr-live" aria-label={t("Telegram QR code")}>
      <canvas ref={canvasRef} />
      <small>{t("Current TDLib link")}</small>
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
  const { t } = useI18n();
  return (
    <div className="qr-flow">
      <QrCodeDisplay link={qrLink} />
      <div className="qr-copy">
        <span className="eyebrow">
          {state === "wait_other_device_confirmation"
            ? t("Confirmation required")
            : t("QR authorization")}
        </span>
        <h3>
          {state === "wait_other_device_confirmation"
            ? t("Approve from Telegram")
            : t("Use Telegram on your phone")}
        </h3>
        <p>
          {state === "wait_other_device_confirmation"
            ? qrLink
              ? t("Scan this current QR code with Telegram on an already authorized device. TDLib refreshes the link frequently.")
              : t("TDLib is waiting for a verified QR link. The development UI never creates a token locally.")
            : t("Open Telegram on an already authorized device and scan the QR code supplied by the approved TDLib flow.")}
        </p>
        <Button disabled={busy} onClick={onStart}>
          {busy ? t("Starting…") : t("Start QR authorization")}
        </Button>
        <Button variant="ghost" onClick={onUsePhone}>
          {t("Use phone number instead")}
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
  const { t } = useI18n();
  return (
    <div className="phone-flow">
      <span className="eyebrow">{t("Phone authorization")}</span>
      <h3>
        {t("Enter your Telegram number")}
        <InfoTip text={t("Use the international format for the account you own. Telegram will deliver the next verification step through its official flow.")} />
      </h3>
      <div className="phone-input-row">
        <select
          aria-label={t("Country calling code")}
          value={countryCode}
          onChange={(event) => setCountryCode(event.target.value)}
          className="ui-input ui-select"
        >
          <option value="+998">{t("Uzbekistan (+998)")}</option>
          <option value="+1">{t("United States / Canada (+1)")}</option>
          <option value="+44">{t("United Kingdom (+44)")}</option>
          <option value="+49">{t("Germany (+49)")}</option>
          <option value="+7">{t("Kazakhstan / Russia (+7)")}</option>
          <option value="+90">{t("Türkiye (+90)")}</option>
        </select>
        <input
          aria-label={t("Telegram phone number")}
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
        {started ? t("Continue with phone number") : t("Start phone authorization")}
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
  const { t } = useI18n();
  return (
    <section className={`panel platform-panel platform-${tone}`}>
      <div className="panel-heading">
        <div className="platform-heading">
          <span className={`platform-icon ${tone}`}>{icon}</span>
          <div>
            <span className="eyebrow">{name}</span>
            <h2>
              {accountType}
              <InfoTip text={description} />
            </h2>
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
          <ExternalLink size={15} /> {t("Open official documentation")}
        </a>
        <span className="state-inline">
          <WifiOff size={15} /> {t("No live connection is created from this card.")}
        </span>
      </div>
    </section>
  );
}

function MaxAccountPanel() {
  const { t } = useI18n();
  const [accountId, setAccountId] = useState("max-default");
  const [token, setToken] = useState("");
  const [status, setStatus] = useState<MaxAccountStatus | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const saveAndTest = () => {
    if (!accountId.trim() || !token) {
      setMessage(
        t("Enter an account identifier and token. The token is never shown again."),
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
            : t("MAX connection could not be tested."),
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
            : t("MAX credential could not be removed."),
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
            <span className="eyebrow">{t("MAX Bot API")}</span>
            <h2>
              {t("Bot connection")}
              <InfoTip text={t("Only user-provided bot credentials are accepted. Tokens are written directly to the native credential vault.")} />
            </h2>
          </div>
        </div>
        <StateBadge
          value={status?.state.replaceAll("_", " ") ?? t("Not configured")}
        />
      </div>
      <div className="form-grid three">
        <Field label={t("Account identifier")}
          info={t("Your own name for this MAX bot account inside WALL-E, for example max-default.")}>
          <input
            aria-label={t("MAX account identifier")}
            value={accountId}
            onChange={(event) => setAccountId(event.target.value)}
            placeholder="max-default"
            className="ui-input"
          />
        </Field>
        <Field label={t("Bot token")}
          info={t("The token of your MAX bot. It goes straight to the system keyring and is never shown in the app.")}>
          <input
            aria-label={t("MAX bot token")}
            type="password"
            value={token}
            onChange={(event) => setToken(event.target.value)}
            placeholder={t("Never stored in the UI")}
            autoComplete="off"
            className="ui-input"
          />
        </Field>
        <div className="field-action">
          <Button disabled={busy} onClick={saveAndTest}>
            {busy ? t("Working…") : t("Save and test")}
          </Button>
        </div>
      </div>
      <div className="control-row secondary-row">
        <Button variant="ghost" disabled={busy} onClick={remove}>
          <X size={15} /> {t("Remove stored credential")}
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
          <ExternalLink size={15} /> {t("MAX Bot API documentation")}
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
  const { t } = useI18n();
  const [accounts, setAccounts] = useState<SyntheticTelegramAccount[]>([]);
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [chats, setChats] = useState<SyntheticChat[]>([]);
  const [selectedChatId, setSelectedChatId] = useState("");
  const [messages, setMessages] = useState<SyntheticMessage[]>([]);
  const [phone, setPhone] = useState("");
  const [code, setCode] = useState("");
  const [draft, setDraft] = useState("");
  const [message, setMessage] = useState(t("Loading synthetic workspace…"));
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
          t("Synthetic data only. No Telegram account or personal messages are accessed."),
        );
      })
      .catch(() =>
        setMessage(
          t("Synthetic workspace is available only inside the desktop shell."),
        ),
      );
  };
  useEffect(refreshAccounts, [t]);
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
      .catch(() => setMessage(t("Synthetic chats could not be loaded.")));
  }, [selectedAccountId, selectedAuthorization, t]);
  useEffect(() => {
    if (
      !selectedAccountId ||
      !selectedChatId ||
      selectedAuthorization !== "ready"
    )
      return;
    void getSyntheticMessages(selectedAccountId, selectedChatId)
      .then(setMessages)
      .catch(() => setMessage(t("Synthetic messages could not be loaded.")));
  }, [selectedAccountId, selectedChatId, selectedAuthorization, t]);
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
            : t("Synthetic authorization could not be updated."),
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
      .catch(() => setMessage(t("Synthetic message could not be sent.")))
      .finally(() => setBusy(false));
  };
  return (
    <section className="panel synthetic-panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">{t("Mock adapter")}</span>
          <h2>
            {t("Local chat workspace")}
            <InfoTip text={t("Deterministic in-memory fixtures for product testing. This panel never calls TDLib, a network, or a live account.")} />
          </h2>
        </div>
        <StateBadge value="Synthetic only" />
      </div>
      <div className="chat-layout">
        <div className="chat-column account-column">
          <h3>{t("Accounts")}</h3>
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
                <h3>{t("Synthetic authorization")}</h3>
                <p>
                  {t("Demo values:")} {t("phone")} <code>+15550001111</code>, {t("code")}{" "}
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
                    {t("Start demo flow")}
                  </Button>
                ) : selectedAccount.authorization === "waiting_phone_number" ? (
                  <>
                    <input
                      aria-label={t("Synthetic phone number")}
                      value={phone}
                      onChange={(event) => setPhone(event.target.value)}
                      placeholder={t("Synthetic phone number")}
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
                      {t("Submit phone")}
                    </Button>
                  </>
                ) : (
                  <>
                    <input
                      aria-label={t("Synthetic authorization code")}
                      value={code}
                      onChange={(event) => setCode(event.target.value)}
                      placeholder={t("Synthetic authorization code")}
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
                      {t("Submit code")}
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
              {t("Disconnect demo account")}
            </Button>
          )}
        </div>
        <div className="chat-column chat-list-column">
          <h3>{t("Chats")}</h3>
          {visibleChats.length === 0 ? (
            <EmptyState
              icon={<MessageSquare size={20} />}
              title={t("No authorized chats")}
              body={t("Authorize a synthetic account in Developer Tools to view fixture chats.")}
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
              <h3>{selectedChat?.title ?? t("Select a chat")}</h3>
              <span>{t("Mock adapter · synthetic data")}</span>
            </div>
            <span className="state-badge success">{t("isolated")}</span>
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
              <p className="empty-copy">{t("No synthetic messages yet.")}</p>
            )}
          </div>
          <div className="message-compose">
            <input
              aria-label={t("Synthetic message")}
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
              placeholder={t("Write a synthetic message")}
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
              {t("Send")}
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
  const { t } = useI18n();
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
  const [mission, setMission] = useState(defaultMissionForm);
  const [checkIn, setCheckIn] = useState(defaultCheckInForm);
  const [message, setMessage] = useState(t("Loading tasks…"));
  const [history, setHistory] = useState<Record<string, TaskRun[]>>({});
  const [busy, setBusy] = useState(false);
  const [formOpen, setFormOpen] = useState(false);
  const [category, setCategory] = useState<TaskCategory>("all");
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const formRef = useRef<HTMLDivElement | null>(null);
  const sorted = useMemo(() => sortTasks(tasks), [tasks]);
  const counts = useMemo(() => countByCategory(tasks), [tasks]);
  const visible = useMemo(() => filterTasks(sorted, category), [sorted, category]);
  const visibleSelected = visible.filter((task) => selected.has(task.id));
  const refresh = () => {
    void getTasks()
      .then((next) => {
        setTasks(next);
        setSelected((current) => pruneSelection(current, next));
        setMessage(t("Tasks are stored in protected local SQLite storage."));
      })
      .catch(() =>
        setMessage(
          t("Task storage is not ready yet; keep the desktop runtime running."),
        ),
      );
  };
  useEffect(refresh, [t]);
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
    setMission(defaultMissionForm());
    setCheckIn(defaultCheckInForm());
    setEnabled(true);
  };
  const openForm = () => {
    setFormOpen(true);
    window.setTimeout(() => formRef.current?.scrollIntoView({ behavior: "smooth", block: "start" }), 0);
  };
  const closeForm = () => {
    clearForm();
    setFormOpen(false);
  };
  const toggleSelected = (id: string) =>
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const selectAllVisible = (on: boolean) =>
    setSelected((current) => {
      const next = new Set(current);
      for (const task of visible) {
        if (on) next.add(task.id);
        else next.delete(task.id);
      }
      return next;
    });
  const deleteSelected = async () => {
    const targets = visibleSelected;
    if (targets.length === 0) return;
    if (!window.confirm(t("Delete {count} selected tasks? Their run history and assignment results are deleted too.", { count: targets.length })))
      return;
    setBusy(true);
    let failed = 0;
    for (const task of targets) {
      try {
        await deleteTask(task.id);
      } catch {
        failed += 1;
      }
    }
    if (editing && targets.some((task) => task.id === editing.id)) closeForm();
    setBusy(false);
    refresh();
    setMessage(
      failed === 0
        ? t("{count} tasks deleted.", { count: targets.length })
        : t("{failed} of {count} tasks could not be deleted.", { failed, count: targets.length }),
    );
  };
  const loadTask = (task: ScheduledTask) => {
    openForm();
    setEditing(task);
    setName(task.name);
    setTimezone(task.timezone);
    setEnabled(task.state === "enabled");
    setScheduleType(task.schedule.type);
    if (task.schedule.type === "one_time")
      setFirstDue(utcToLocalInput(task.schedule.at));
    if (task.schedule.type === "interval")
      setIntervalSeconds(String(task.schedule.seconds));
    if (task.schedule.type === "weekly")
      setWeekday(String(task.schedule.weekday));
    if (task.schedule.type === "daily" || task.schedule.type === "weekly")
      setLocalTime(
        `${String(task.schedule.hour).padStart(2, "0")}:${String(task.schedule.minute).padStart(2, "0")}`,
      );
    setFirstDue(utcToLocalInput(task.next_due_at));
    setActionType(task.action.type);
    if (task.action.type === "notification") {
      setTitle(task.action.title);
      setBody(task.action.body);
    }
    if (task.action.type === "ai_prompt") setPrompt(task.action.prompt);
    const missionForm = missionFormFromAction(task.action);
    if (missionForm) setMission(missionForm);
    const checkInForm = checkInFormFromAction(task.action);
    if (checkInForm) setCheckIn(checkInForm);
    if (task.action.type === "synthetic_messenger") {
      setAccountId(task.action.account_id);
      setChatId(task.action.chat_id);
      setBody(task.action.body);
    }
  };
  const validate = () => {
    if (!name.trim()) return t("Add a task name.");
    if (!timezone.trim())
      return t("Add an IANA timezone, for example Asia/Tashkent.");
    if (
      scheduleType === "one_time" &&
      Number.isNaN(new Date(firstDue).getTime())
    )
      return t("Choose a valid date and time.");
    if (
      scheduleType === "interval" &&
      (!Number.isFinite(Number(intervalSeconds)) || Number(intervalSeconds) < 1)
    )
      return t("Interval must be at least one second.");
    if (
      (scheduleType === "daily" || scheduleType === "weekly") &&
      !/^([01]\d|2[0-3]):[0-5]\d$/.test(localTime)
    )
      return t("Choose a valid local execution time.");
    if (
      scheduleType === "weekly" &&
      (Number(weekday) < 1 || Number(weekday) > 7)
    )
      return t("Choose a weekday.");
    if (actionType === "notification" && (!title.trim() || !body.trim()))
      return t("Add a notification title and message.");
    if (actionType === "ai_prompt" && !prompt.trim())
      return t("Add an AI prompt.");
    if (
      actionType === "synthetic_messenger" &&
      (!accountId.trim() || !chatId.trim() || !body.trim())
    )
      return t("Add the synthetic account, chat, and message.");
    if (actionType === "telegram_mission") {
      const problem = validateMissionForm(mission);
      if (problem) return t(problem);
    }
    if (actionType === "telegram_check_in") {
      const problem = validateCheckInForm(checkIn);
      if (problem) return t(problem);
    }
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
    actionType === "telegram_check_in"
      ? checkInAction(checkIn)
      : actionType === "telegram_mission"
      ? missionAction(mission)
      : actionType === "notification"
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
        setMessage(editing ? t("Task updated.") : t("Task created."));
        closeForm();
        refresh();
      })
      .catch((error: unknown) =>
        setMessage(
          typeof error === "string" ? error : t("Task could not be saved."),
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
      .catch(() => setMessage(t("Task state could not be changed.")));
  };
  const run = (task: ScheduledTask) => {
    setMessage(t("Running {name} now…", { name: task.name }));
    void runTaskNow(task.id)
      .then((ran) =>
        setMessage(
          ran
            ? t("Task run completed; see execution history.")
            : t("Task was not available for execution."),
        ),
      )
      .then(refresh)
      .catch((error: unknown) =>
        setMessage(typeof error === "string" ? error : t("Task could not run.")),
      );
  };
  const showHistory = (task: ScheduledTask) => {
    void getTaskHistory(task.id)
      .then((runs) =>
        setHistory((current) => ({ ...current, [task.id]: runs })),
      )
      .catch(() => setMessage(t("Task history could not be loaded.")));
  };
  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <span className="eyebrow">{t("Task scheduler")}</span>
          <h2>
            {editing ? t("Edit task") : formOpen ? t("Create a task") : t("Tasks")}
            <InfoTip text={t("Persisted locally. Missed recurring occurrences are skipped safely and unfinished runs are recovered by the runtime.")} />
          </h2>
        </div>
        <div className="control-row">
          <Button
            variant="secondary"
            icon={<MessagesSquare size={15} />}
            onClick={() => {
              clearForm();
              setName(t("Conversation task"));
              setActionType("telegram_mission");
              openForm();
            }}
          >
            {t("New conversation (AI)")}
          </Button>
          <Button
            variant="secondary"
            icon={<ListTodo size={15} />}
            onClick={() => {
              clearForm();
              setName(t("Daily assignment"));
              setScheduleType("daily");
              setActionType("telegram_check_in");
              openForm();
            }}
          >
            {t("New assignment")}
          </Button>
          <Button
            variant="secondary"
            onClick={() => {
              clearForm();
              openForm();
            }}
          >
            {t("New task")}
          </Button>
        </div>
      </div>
      {formOpen && (
      <div className="task-form" ref={formRef}>
      <div className="form-grid two">
        <Field label={t("Task name")}
          info={t("Your own name for the task, shown in the task list and run history.")}>
          <input
            aria-label={t("Task name")}
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder={t("Task name")}
            className="ui-input"
          />
        </Field>
        <Field label={t("Timezone")}
          info={t("The time zone for the task's times, for example Asia/Tashkent.")}>
          <input
            aria-label={t("Task timezone")}
            value={timezone}
            onChange={(event) => setTimezone(event.target.value)}
            placeholder="Asia/Tashkent"
            className="ui-input"
          />
        </Field>
        <Field label={t("Schedule")}
          info={t("One-time runs once. Recurring interval repeats every N seconds. Daily and Weekly run at a set local time.")}>
          <select
            aria-label={t("Schedule type")}
            value={scheduleType}
            onChange={(event) =>
              setScheduleType(event.target.value as TaskSchedule["type"])
            }
            className="ui-input ui-select"
          >
            <option value="one_time">{t("One-time")}</option>
            <option value="interval">{t("Recurring interval")}</option>
            <option value="daily">{t("Daily")}</option>
            <option value="weekly">{t("Weekly")}</option>
          </select>
        </Field>
        {scheduleType === "interval" ? (
          <Field label={t("Interval (seconds)")}
          info={t("How many seconds pass between runs.")}>
            <input
              aria-label={t("Interval seconds")}
              type="number"
              min="1"
              value={intervalSeconds}
              onChange={(event) => setIntervalSeconds(event.target.value)}
              className="ui-input"
            />
          </Field>
        ) : (
          <Field label={t("First execution")}
          info={t("The date and time of the first (or only) run. Type the hour and minutes in the time box.")}>
            {/* Separate date and time inputs: the WebKitGTK picker for
                `datetime-local` only offers a calendar, so the hour could
                not be chosen. The state keeps the `YYYY-MM-DDTHH:MM` form. */}
            <div className="date-time-row">
              <input
                aria-label={t("First execution date")}
                type="date"
                value={firstDue.slice(0, 10)}
                onChange={(event) =>
                  event.target.value &&
                  setFirstDue(`${event.target.value}T${firstDue.slice(11, 16) || "09:00"}`)
                }
                className="ui-input"
              />
              <input
                aria-label={t("First execution time")}
                type="time"
                value={firstDue.slice(11, 16)}
                onChange={(event) =>
                  event.target.value &&
                  setFirstDue(`${firstDue.slice(0, 10)}T${event.target.value}`)
                }
                className="ui-input"
              />
            </div>
          </Field>
        )}
        {(scheduleType === "daily" || scheduleType === "weekly") && (
          <Field label={t("Local time")}
          info={t("The time of day the task runs, in the task's time zone.")}>
            <input
              aria-label={t("Local execution time")}
              type="time"
              value={localTime}
              onChange={(event) => setLocalTime(event.target.value)}
              className="ui-input"
            />
          </Field>
        )}
        {scheduleType === "weekly" && (
          <Field label={t("Weekday")}
          info={t("The day of the week the task runs.")}>
            <select
              aria-label={t("Weekday")}
              value={weekday}
              onChange={(event) => setWeekday(event.target.value)}
              className="ui-input ui-select"
            >
              <option value="1">{t("Monday")}</option>
              <option value="2">{t("Tuesday")}</option>
              <option value="3">{t("Wednesday")}</option>
              <option value="4">{t("Thursday")}</option>
              <option value="5">{t("Friday")}</option>
              <option value="6">{t("Saturday")}</option>
              <option value="7">{t("Sunday")}</option>
            </select>
          </Field>
        )}
        <Field label={t("Action")}
          info={t("What the task does: a desktop notification, a standalone AI request, a conversation with a person (AI), an assignment with reminders to several people, or a synthetic test message.")}>
          <select
            aria-label={t("Task action")}
            value={actionType}
            onChange={(event) => {
              const next = event.target.value as TaskAction["type"];
              if (next === "telegram_mission" && name === "Synthetic reminder")
                setName(t("Conversation task"));
              if (next === "telegram_check_in" && name === "Synthetic reminder")
                setName(t("Daily assignment"));
              setActionType(next);
            }}
            className="ui-input ui-select"
          >
            <option value="notification">{t("Desktop notification")}</option>
            <option value="ai_prompt">{t("Standalone AI prompt")}</option>
            <option value="synthetic_messenger">
              {t("Synthetic messenger action")}
            </option>
            <option value="telegram_mission">
              {t("Conversation with a person (AI)")}
            </option>
            <option value="telegram_check_in">
              {t("Assignment and reminders")}
            </option>
          </select>
        </Field>
        {actionType === "telegram_mission" || actionType === "telegram_check_in" ? null : actionType === "ai_prompt" ? (
          <Field label={t("Prompt")}
          info={t("The text sent to the AI when the task runs. The run history shows whether it succeeded.")}>
            <textarea
              aria-label={t("Task AI prompt")}
              value={prompt}
              onChange={(event) => setPrompt(event.target.value)}
              rows={3}
              className="ui-input"
            />
          </Field>
        ) : (
          <Field
            label={
              actionType === "notification" ? t("Message") : t("Synthetic message")
            }
            info={t("The text of the notification, or of the test message for the synthetic messenger.")}
          >
            <textarea
              aria-label={t("Task body")}
              value={body}
              onChange={(event) => setBody(event.target.value)}
              rows={3}
              className="ui-input"
            />
          </Field>
        )}
        {actionType === "notification" && (
          <Field label={t("Notification title")}
          info={t("The title of the desktop notification.")}>
            <input
              aria-label={t("Notification title")}
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder={t("Notification title")}
              className="ui-input"
            />
          </Field>
        )}
        {actionType === "synthetic_messenger" && (
          <>
            <Field label={t("Synthetic account")}
          info={t("An account of the built-in test messenger. Synthetic actions never reach real messengers.")}>
              <input
                aria-label={t("Synthetic account")}
                value={accountId}
                onChange={(event) => setAccountId(event.target.value)}
                className="ui-input"
              />
            </Field>
            <Field label={t("Synthetic chat")}
          info={t("A chat of the built-in test messenger.")}>
              <input
                aria-label={t("Synthetic chat")}
                value={chatId}
                onChange={(event) => setChatId(event.target.value)}
                className="ui-input"
              />
            </Field>
          </>
        )}
      </div>
      {actionType === "telegram_mission" && (
        <MissionFields form={mission} onChange={setMission} />
      )}
      {actionType === "telegram_check_in" && (
        <CheckInFields form={checkIn} onChange={setCheckIn} />
      )}
      <div className="control-row form-actions">
        <Toggle label={t("Enabled")}
          info={t("Off keeps the task but does not run it.")} checked={enabled} onChange={setEnabled} />
        <Button disabled={busy} onClick={save}>
          {busy ? t("Saving…") : editing ? t("Save changes") : t("Create task")}
        </Button>
        <Button variant="ghost" onClick={closeForm}>
          {editing ? t("Cancel edit") : t("Close")}
        </Button>
      </div>
      </div>
      )}
      {tasks.length > 0 && (
        <div className="task-toolbar">
          <div className="filter-chips" role="group" aria-label={t("Show tasks")}>
            {TASK_CATEGORIES.filter((item) => item.id === "all" || counts[item.id] > 0).map((item) => (
              <button
                key={item.id}
                className={category === item.id ? "filter-chip is-selected" : "filter-chip"}
                aria-pressed={category === item.id}
                onClick={() => setCategory(item.id)}
              >
                {t(item.label)} <span className="mono">{counts[item.id]}</span>
              </button>
            ))}
          </div>
          <div className="control-row">
            <label className="task-select-all">
              <input
                type="checkbox"
                checked={visible.length > 0 && visibleSelected.length === visible.length}
                onChange={(event) => selectAllVisible(event.target.checked)}
              />
              {t("Select all")}
            </label>
            <Button
              variant="danger"
              disabled={busy || visibleSelected.length === 0}
              onClick={() => void deleteSelected()}
            >
              {t("Delete selected ({count})", { count: visibleSelected.length })}
            </Button>
          </div>
        </div>
      )}
      <div className="task-list">
        {tasks.length === 0 ? (
          <EmptyState
            icon={<ListTodo size={22} />}
            title={t("No tasks yet")}
            body={t("Create a task to schedule a local notification or synthetic action.")}
          />
        ) : (
          visible.map((task) => (
            <TaskRow
              key={task.id}
              task={task}
              selected={selected.has(task.id)}
              onSelect={() => toggleSelected(task.id)}
              history={history[task.id]}
              onToggle={toggle}
              onRun={run}
              onHistory={showHistory}
              onEdit={loadTask}
              onCancel={() =>
                void setTaskState(task.id, "cancelled").then(refresh)
              }
              onDelete={() => {
                if (window.confirm(t("Delete this task?")))
                  void deleteTask(task.id)
                    .then(() => {
                      if (editing?.id === task.id) closeForm();
                      refresh();
                    })
                    .catch((error: unknown) =>
                      setMessage(typeof error === "string" ? error : t("Task could not be deleted.")),
                    );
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
  selected,
  onSelect,
  history,
  onToggle,
  onRun,
  onHistory,
  onEdit,
  onCancel,
  onDelete,
}: {
  task: ScheduledTask;
  selected: boolean;
  onSelect: () => void;
  history?: TaskRun[];
  onToggle: (task: ScheduledTask) => void;
  onRun: (task: ScheduledTask) => void;
  onHistory: (task: ScheduledTask) => void;
  onEdit: (task: ScheduledTask) => void;
  onCancel: () => void;
  onDelete: () => void;
}) {
  const { t, tx, locale } = useI18n();
  return (
    <article className="task-row" data-status={statusTone(task.state)}>
      <div>
        <div className="task-title-row">
          <input
            type="checkbox"
            aria-label={t("Select {name}", { name: task.name })}
            checked={selected}
            onChange={onSelect}
          />
          <strong>{task.name}</strong>
          <StateBadge value={task.state} />
        </div>
        <p>
          {tx(task.action.type.replaceAll("_", " "))} · {t("next")}{" "}
          {task.next_due_at
            ? formatTaskTime(task.next_due_at, locale)
            : t("not scheduled")}{" "}
          · {task.timezone}
        </p>
      </div>
      <div className="task-actions">
        {task.state !== "cancelled" && (
          <Button variant="link" onClick={() => onToggle(task)}>
            {task.state === "enabled" ? t("Disable") : t("Enable")}
          </Button>
        )}
        <Button
          variant="link"
          disabled={task.state !== "enabled"}
          onClick={() => onRun(task)}
        >
          {t("Run now")}
        </Button>
        <Button variant="link" onClick={() => onHistory(task)}>
          {t("History")}
        </Button>
        <Button
          variant="link"
          disabled={task.state === "cancelled"}
          onClick={() => onEdit(task)}
        >
          {t("Edit")}
        </Button>
        {task.state !== "cancelled" && (
          <Button variant="link" onClick={onCancel}>
            {t("Cancel")}
          </Button>
        )}
        <Button variant="link-danger" onClick={onDelete}>
          {t("Delete")}
        </Button>
      </div>
      {history && (
        <div className="history-list">
          {history.length === 0 ? (
            <span>{t("No executions yet.")}</span>
          ) : (
            history.map((run) => (
              <span className="status-entry" data-status={taskRunTone(run.state)} key={run.id}>
                {formatTaskTime(run.scheduled_at, locale)} · <span className="mono">{run.state}</span>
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
  return localDateTimeInput(new Date(Date.now() + 60_000));
}
/** `datetime-local` value in the computer's own time zone (not UTC). */
function localDateTimeInput(date: Date) {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
function utcToLocalInput(value: string | null | undefined) {
  const date = value ? new Date(value) : null;
  return date && !Number.isNaN(date.getTime()) ? localDateTimeInput(date) : defaultTaskDateTime();
}
function formatTaskTime(value: string, locale: string) {
  return new Date(value).toLocaleString(locale);
}

export function Button({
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
export function Field({
  label,
  info,
  children,
}: {
  label: string;
  /** Explanation shown by the "i" button next to the label. */
  info?: string;
  children: ReactNode;
}) {
  return (
    <label className="field">
      <span className="field-label">
        {label}
        {info && <InfoTip text={info} />}
      </span>
      {children}
    </label>
  );
}
export function Toggle({
  label,
  info,
  checked,
  onChange,
}: {
  label: string;
  /** Explanation shown by the "i" button next to the label. */
  info?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="toggle-control">
      <span className="toggle-label">
        {label}
        {info && <InfoTip text={info} />}
      </span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
    </label>
  );
}
export function PageHeader({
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
        <h1>
          {title}
          <InfoTip text={description} />
        </h1>
      </div>
      {action && <div>{action}</div>}
    </div>
  );
}
export function SectionHeading({
  eyebrow,
  title,
  info,
  action,
}: {
  eyebrow: string;
  title: string;
  /** Explanation shown by the "i" button next to the title. */
  info?: string;
  action?: ReactNode;
}) {
  return (
    <div className="section-heading">
      <div>
        <span className="eyebrow">{eyebrow}</span>
        <h2>
          {title}
          {info && <InfoTip text={info} />}
        </h2>
      </div>
      {action}
    </div>
  );
}
function StateBadge({ value }: { value: string }) {
  const { tx } = useI18n();
  return (
    <span className="state-badge" data-status={statusTone(value)}>
      {tx(value)}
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
  const { tx } = useI18n();
  return (
    <div className={`connection-summary ${tone}`} data-status={statusTone(status)}>
      <span className="summary-icon">{icon}</span>
      <div>
        <strong>{name}</strong>
        <span>{tx(status)}</span>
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
export function EmptyState({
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
