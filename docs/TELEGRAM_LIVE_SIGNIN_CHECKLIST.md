# Telegram live sign-in checklist (owner-run)

- Status: prepared 2026-12-10; to be executed by the project owner only.
- Scope: one live phone sign-in and one live QR sign-in on the owner's own
  account, then chat listing after each. No messages are sent; AI stays off.
- Report results back so they can be recorded in `docs/STATUS.md`. Do not
  paste phone numbers, codes, passwords, chat titles or screenshots with
  personal data — counts and PASS/FAIL are enough.

## 0. Prerequisites

1. Rotate the application credentials at <https://my.telegram.org> → API
   development tools (see `docs/TELEGRAM_CREDENTIAL_INCIDENT.md`).
2. Put the new values in the repository-root `.env` (mode `600`):
   `WALLE_TELEGRAM_API_ID=…` and `WALLE_TELEGRAM_API_HASH=…`. The old
   `TG_API_ID`/`TG_API_HASH` lines are only fallbacks; delete them or update
   them too so no stale credential remains.
3. `bash scripts/check-no-secrets.sh` exits 0 and `git status` shows `.env`
   is not tracked.
4. On branch `feat/telegram-auth-session-lifecycle`, clean tree, checks
   green (see STATUS.md).
5. Start from no previous session: `~/.local/share/org.walle.desktop/telegram/`
   should not contain an account directory from an earlier attempt.

## 1. Launch with the gate opened for this run only

The authorization gate is no longer read from `.env`. Open it per launch:

```sh
WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev
```

Expected: the "Authorization is unavailable" banner is gone. If it says the
API ID/hash is missing or invalid instead, the `.env` values were not read.

## 2. Phone sign-in

| # | Step | Expected |
|---|---|---|
| P1 | Choose **Phone number**, enter the number | Code-entry prompt; code arrives in Telegram |
| P2 | Enter a deliberately wrong code once | Error `TELEGRAM_TDLIB_ERROR_RESPONSE`; still on code entry |
| P3 | Enter the correct code | Password prompt if two-step verification is on, otherwise signed in |
| P4 | (2FA only) Enter a wrong password once, then the right one | Error, stays on password; then signed in |
| P5 | Account info | Your name/username shown; no phone number or secret echoed |
| P6 | Open Chats | Chat count roughly matches the Telegram app's main list (TDLib loads up to the configured limit); private chats show as direct, groups as group, channels as channel; unread counts match |
| P7 | Quit and relaunch with the same command | Session restored without re-entering code/password; chats load |
| P8 | Log out inside WALL-E | Returns to sign-in; in the phone's Telegram → Settings → Devices the WALL-E session is gone |

## 3. QR sign-in

| # | Step | Expected |
|---|---|---|
| Q1 | Choose **Scan QR code** | QR appears |
| Q2 | Wait ~30 s without scanning | QR refreshes to a new code |
| Q3 | Scan from the phone: Telegram → Settings → Devices → Link Desktop Device | Signed in (2FA password prompt if enabled) |
| Q4 | Account info and Chats | Same checks as P5–P6 |
| Q5 | Relaunch | Session restored (as P7) |
| Q6 | Log out inside WALL-E | As P8 |

## 4. Cleanup

1. Confirm in Telegram → Settings → Devices that no WALL-E session remains.
2. Optionally remove `~/.local/share/org.walle.desktop/telegram/` (TDLib data,
   encrypted with the vault-held key).
3. Do not commit `.env` or any session data.

## 5. Report back

For each step ID: PASS / FAIL, plus any `TELEGRAM_*` error code shown, the
chat count seen in WALL-E vs. roughly in Telegram, OS and whether two-step
verification was on.
