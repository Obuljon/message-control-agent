# ADR-0021: Load Telegram application credentials in the Rust composition layer

- Status: accepted for local development
- Date: 2026-12-06

## Context

Telegram application credentials (`TG_API_ID` and `TG_API_HASH`) are shared by
the owner's approved Telegram application, while TDLib database keys and
sessions must remain isolated per account. Passing application credentials from
the React authorization page through IPC unnecessarily widened the secret
boundary and made the normal login workflow responsible for developer setup.

## Decision

Load `TG_API_ID` and `TG_API_HASH` once at desktop startup in Rust using the
repository-root `.env` file for local development, with process environment
variables taking precedence through `dotenvy`. Validate the values before
storing them in an in-memory Rust-only configuration object. Expose only a
non-secret availability state (`available`, `missing` or `invalid`) through the
existing Telegram status IPC.

Use the same validated application configuration for every explicitly
authorized account. Keep each account's TDLib database key in the native
credential vault under its account-scoped key. Do not persist or return the
application hash through Tauri IPC, React state, logs or frontend assets.

Automated tests use synthetic configuration and never read the developer's
`.env` file.

## Alternatives rejected

- React-owned configuration: rejected because it exposes credentials to the
  frontend and broadens the IPC boundary.
- Per-account API credential copies: rejected because application credentials
  are shared and account session isolation belongs to TDLib database keys.
- Plaintext committed configuration or database storage: rejected by the
  project's secret-handling requirements.

## Consequences

- Changing local application credentials requires restarting WALL-E.
- Missing or invalid values fail closed with an actionable readiness message.
- The debug authorization gate remains independent and default-deny.
- The local development `.env` file must remain untracked; `.env.example`
  documents only empty placeholders.
