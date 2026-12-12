# ADR-0021: Provision Telegram application configuration in the Rust boundary

- Status: accepted for application-owned configuration
- Date: 2026-12-10

## Context

Telegram MTProto/TDLib requires an application-owned `api_id` and `api_hash`.
The reference login utility loads `TG_API_ID` and `TG_API_HASH` from a local
`.env` file. WALL-E must support the same convenient development startup while
keeping configuration inside Rust and avoiding the historical credential
exposure associated with commit `14fbc77`.

Application credentials are not account credentials, but they are still
sensitive build inputs. They must not be entered through React, returned over
IPC, stored in account records, logged, or committed.

## Decision

The desktop composition layer uses an application-owned provider that, in debug
builds, loads the repository-root `.env` and reads
`WALLE_TELEGRAM_API_ID`/`WALLE_TELEGRAM_API_HASH`, with
`TG_API_ID`/`TG_API_HASH` as development-only fallbacks. The provider validates
the values and stores the hash in `SecretValue` in Rust memory only. Existing
process variables remain authoritative. Release builds do not load a local
`.env`.

If valid values were not provisioned at build time, the backend reports the
explicit `configuration_unavailable` state and the authorization gate remains
closed. The frontend shows only availability and sanitized readiness reasons.

Local development may use the ignored repository-root `.env`, a secret manager,
or the process environment before starting Tauri. Release environments must
use a protected provisioning mechanism. No value is returned over IPC or sent
to React.

The repository-root `.env` remains ignored and is supported only for local
debug development. No application credential is stored in Telegram account
rows; account-specific TDLib database keys remain in the OS vault.

## Alternatives rejected

- User-managed `.env` in the normal UI: rejected; local `.env` is supported
  only as a developer startup mechanism and is never exposed to users.
- React-owned configuration: rejected because it exposes credentials to the
  frontend and broadens the IPC boundary.
- Per-account application credential copies: rejected because application
  credentials are shared while session keys must remain account-scoped.
- Plaintext committed configuration or database storage: rejected by the
  security requirements.
- Runtime download from a WALL-E backend: rejected because the product is
  local-first and must not require a centralized service.

## Consequences

- Builds without provisioned application values remain usable for mock and
  synthetic features but cannot authorize Telegram accounts.
- Changing application values requires a development restart or controlled
  release provisioning; the normal user has no configuration step.
- Distribution owners must protect build inputs and rotate exposed values
  through Telegram's official application-management flow.
- TDLib remains the only authoritative Telegram runtime; this ADR does not
  change account session or chat behavior.
