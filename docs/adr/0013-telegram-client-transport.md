# ADR-0013: Use official TDLib behind a Telegram transport port

- Status: accepted for Telegram integration preparation
- Date: 2026-12-06

## Context

WALL-E needs authorized personal-account Telegram support for incoming
messages, chat discovery, history and outgoing messages. The official Bot API
is bot-only. Telegram's official TDLib supports user authorization and the
required client capabilities, but it is a native C++ dependency with a
cross-platform build and licensing boundary.

The upstream Grammers repository is archived, raw MTProto would make WALL-E
responsible for protocol and security maintenance, and available Rust TDLib
wrappers either lag the current TDLib surface or distribute third-party native
artifacts that require a separate supply-chain review.

## Alternatives

1. Official Bot API. Rejected as the primary integration because it cannot
   access a user's personal account, history or arbitrary authorized chats.
2. Grammers. Rejected for a new security-sensitive integration because the
   upstream repository is archived.
3. Raw MTProto. Rejected because it creates unnecessary protocol and crypto
   maintenance responsibility.
4. Third-party Rust TDLib wrapper with prebuilt native binaries. Rejected as a
   default dependency until binary provenance, update policy and all target
   artifacts receive security review.
5. Official TDLib JSON interface behind a narrow Rust FFI/transport port.

## Decision

Select official TDLib as the Telegram client engine. Keep `wall-e-runtime`
independent of TDLib and Tauri by defining a Telegram transport port in the
adapter crate. The current slice implements that port with synthetic mocks and
typed authorization/error mapping. Native TDLib build and FFI integration are
separate work requiring pinned source, reproducible Windows/macOS/Linux builds,
native packaging review and owner approval before live authentication.

Telegram API hashes and TDLib database encryption keys belong in the existing
native credential vault. TDLib's encrypted local database remains separate from
WALL-E's ordinary SQLite database. WALL-E must not persist real personal
messages in its SQLite schema until ADR-0010's encryption gate is satisfied.

## Consequences

The architecture preserves the universal adapter contract and deterministic
tests while avoiding a stale or unreviewed native wrapper. It adds a native
build/FFI task before live use and requires Telegram-specific disclosure,
consent, rate-limit and privacy handling. Telegram-originated data must not be
used for AI training or processing until the platform terms and privacy review
explicitly permit a particular use.

## Revisit when

Revisit if official TDLib changes licensing/build requirements, a maintained
Rust binding gains audited reproducible artifacts, or Telegram changes the
Bot API to support the required personal-account surface.
