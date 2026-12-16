import { useEffect, useRef, useState } from "react";
import { Bell } from "lucide-react";
import { useI18n, type MessageKey } from "../lib/i18n";
import { unreadCount } from "../lib/notifications";
import { getTelegramAutoReplyLog, onTelegramAutoReply, type AutoReplyLogEntry } from "../lib/runtime";

const SEEN_KEY = "walle.notifications.seenAt";
const MAX_ENTRIES = 100;

const OUTCOME_LABEL: Record<AutoReplyLogEntry["outcome"], MessageKey> = {
  sent: "Sent",
  asked_owner: "Asked you",
  skipped: "Skipped",
  failed: "Failed",
};

function readSeenAt(): number {
  try {
    const value = Number(window.localStorage.getItem(SEEN_KEY));
    return Number.isFinite(value) ? value : 0;
  } catch {
    return 0;
  }
}

function writeSeenAt(value: number) {
  try {
    window.localStorage.setItem(SEEN_KEY, String(value));
  } catch {
    // Storage unavailable: the badge simply resets next start.
  }
}

/** Top-bar bell with the automatic-reply notifications (newest first). */
export function NotificationBell({ onOpenChats }: { onOpenChats: () => void }) {
  const { t, tx, locale } = useI18n();
  const [entries, setEntries] = useState<AutoReplyLogEntry[]>([]);
  const [seenAt, setSeenAt] = useState(readSeenAt);
  const [open, setOpen] = useState(false);
  // What was "new" when the panel opened, so highlights survive marking read.
  const [highlightAfter, setHighlightAfter] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let active = true;
    void getTelegramAutoReplyLog()
      .then((next) => {
        // The backend keeps the oldest first; show the newest first.
        if (active) setEntries([...next].sort((a, b) => b.at_ms - a.at_ms).slice(0, MAX_ENTRIES));
      })
      .catch(() => undefined);
    const unlisten = onTelegramAutoReply((entry) => {
      if (active) setEntries((current) => [entry, ...current].slice(0, MAX_ENTRIES));
    }).catch(() => undefined);
    return () => {
      active = false;
      void unlisten.then((stop) => stop?.());
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);

  const unread = unreadCount(entries, seenAt);
  const toggle = () => {
    if (!open && entries.length > 0) {
      setHighlightAfter(seenAt);
      const newest = entries[0].at_ms;
      setSeenAt(newest);
      writeSeenAt(newest);
    }
    setOpen((value) => !value);
  };

  return (
    <div className="notification-bell" ref={rootRef}>
      <button
        className="icon-button"
        aria-haspopup="true"
        aria-expanded={open}
        title={t("Notifications")}
        aria-label={unread > 0 ? t("Notifications: {count} new", { count: unread }) : t("Notifications")}
        onClick={toggle}
      >
        <Bell size={17} />
        {unread > 0 && <span className="notification-badge">{unread > 99 ? "99+" : unread}</span>}
      </button>
      {open && (
        <div className="notification-panel" role="dialog" aria-label={t("Notifications")}>
          <div className="notification-panel-head">
            <strong>{t("Automatic replies")}</strong>
            <button
              className="link-button"
              onClick={() => {
                setOpen(false);
                onOpenChats();
              }}
            >
              {t("Open Chats")}
            </button>
          </div>
          {entries.length === 0 ? (
            <p className="empty-copy">{t("No automatic replies yet.")}</p>
          ) : (
            <ol className="auto-reply-log">
              {entries.map((entry) => (
                <li
                  key={`${entry.at_ms}-${entry.chat_id}-${entry.outcome}`}
                  data-outcome={entry.outcome}
                  className={entry.outcome !== "skipped" && entry.at_ms > highlightAfter ? "is-new" : undefined}
                >
                  <div>
                    <strong>{entry.chat_title ?? entry.chat_id}</strong>
                    <small>
                      {new Date(entry.at_ms).toLocaleString(locale)} · {t(OUTCOME_LABEL[entry.outcome])}
                      {entry.connection_label ? ` · ${entry.connection_label}` : ""}
                      {entry.waited_ms && entry.waited_ms >= 1_000
                        ? ` · ${t("waited {seconds} s", { seconds: Math.round(entry.waited_ms / 1_000) })}`
                        : ""}
                    </small>
                  </div>
                  {entry.text ? <p>{entry.text}</p> : <p className="muted">{tx(entry.detail)}</p>}
                </li>
              ))}
            </ol>
          )}
        </div>
      )}
    </div>
  );
}
