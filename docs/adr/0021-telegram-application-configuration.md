# ADR-0021: Provision Telegram application configuration inside the build

- Status: accepted for application-owned configuration
- Date: 2026-12-10

## Context

Telegram MTProto/TDLib requires an application-owned `api_id` and `api_hash`.
The previous development implementation loaded `TG_API_ID` and `TG_API_HASH`
from a repository-root `.env` file. That made a developer file part of the
runtime contract, confused normal users, and contributed to the historical
credential exposure in commit `14fbc77`.

Application credentials are not account credentials, but they are still
sensitive build inputs. They must not be entered through React, returned over
IPC, stored in account records, logged, or committed.

## Decision

The desktop composition layer now uses an application-owned provider that reads
the build-time variables `WALLE_TELEGRAM_API_ID` and
`WALLE_TELEGRAM_API_HASH` through Rust's `option_env!`. The provider validates
the values and stores the hash in `SecretValue` in Rust memory only.

If valid values were not provisioned at build time, the backend reports the
explicit `configuration_unavailable` state and the authorization gate remains
closed. The frontend shows only availability and sanitized readiness reasons.

Local development provisions these values through a secret manager or the
process environment before starting the Tauri build. Release pipelines may
inject them as protected build secrets. The resulting desktop binary can be
inspected by its user, so application credentials embedded in a distributed
binary are not confidential; no documentation or UI claims otherwise.

The repository-root `.env` file is no longer read by the application. It
remains ignored as a defensive measure and must not be used as a supported
configuration mechanism. No application credential is stored in Telegram
account rows; account-specific TDLib database keys remain in the OS vault.

## Alternatives rejected

- User-managed `.env`: rejected because normal users must not configure
  developer files and the previous mode caused a credential incident.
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
- Changing application values requires a new desktop build or development
  rebuild; the normal user has no configuration step.
- Distribution owners must protect build inputs and rotate exposed values
  through Telegram's official application-management flow.
- TDLib remains the only authoritative Telegram runtime; this ADR does not
  change account session or chat behavior.
