# ADR-0020: Expose verified TDLib QR authorization state

- Status: accepted for gated Telegram authorization
- Date: 2026-12-06

## Context

TDLib 1.8.71 exposes QR authorization through
`requestQrCodeAuthentication`, followed by
`authorizationStateWaitOtherDeviceConfirmation` containing a frequently
updated `tg://login?token=` link. The existing UI had only a placeholder and
could not distinguish a current QR link from an expired or cancelled flow.

## Decision

Extend the existing Telegram transport result with an account-scoped
authorization snapshot: the typed state plus an optional validated QR link.
The native transport requests QR authorization through TDLib, consumes later
authorization updates for refresh, and clears the link on every non-QR or
terminal state. Tauri exposes the snapshot through the existing gated IPC
boundary. React renders a local QR code only when the backend supplies a
validated link; synthetic fixtures remain non-scannable.

## Consequences

- TDLib remains behind the existing transport boundary; no new runtime layer
  or session storage is introduced.
- QR links are transient IPC data only. They are not logged, persisted,
  forwarded to a QR service, or returned by unrelated commands.
- Default-deny authorization, vault-backed credentials, account isolation and
  the existing live-auth approval gate remain unchanged.
- A real QR authorization test still requires separate owner approval and a
  platform-compliant Telegram account test.
