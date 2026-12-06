# Telegram authorization MVP

Status: implemented on `feat/telegram-authorization`; live authentication
remains disabled unless a separately approved debug gate is explicitly enabled.

## Boundary

The desktop composition layer owns the authorization IPC and delegates protocol
operations to the existing account-scoped native TDLib transport. Rust validates
account identifiers and input shapes, stores the API hash and TDLib database key
only through the native credential vault, and returns only a sanitized account
identifier, state and generic message. React never receives a credential or
session key.

The live path is default-deny. For a separately approved Linux test only, the
owner must explicitly launch the debug application with
`WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1`. Automated tests never set this
variable and never authenticate an account.

## State transitions

```text
closed -> wait_tdlib_parameters -> wait_phone_number -> wait_code
       -> wait_password -> ready

any pending state --cancel--> closed       (local close; session is preserved)
ready             --log out--> logging_out -> closed
```

TDLib may also produce `wait_email_address`, `wait_email_code`,
`wait_other_device_confirmation`, `wait_registration` or
`wait_premium_purchase`. The interface reports these states and fails closed
where this MVP does not collect the required additional input.

Cancel closes the account-scoped TDLib client without logging out, preserving
the encrypted account session for a later `start or resume` operation. Logout
uses TDLib `logOut`; after `closed`, the local TDLib database key is removed
from the OS vault. The API hash remains in the vault for explicit reuse.

## Security and policy limits

- Phone numbers, codes and passwords are write-only command inputs and are not
  persisted, logged or returned in status responses.
- Account IDs select the TDLib session directory and credential keys; no
  account can use another account's session path.
- No message history, incoming updates, outbound messages or AI processing is
  enabled by this authorization surface.
- The API hash must belong to the user's own approved Telegram application.
- No automated tests use live credentials, live accounts or network access.

The implementation follows TDLib's asynchronous `updateAuthorizationState`
contract and the official API terms. The current official documentation
requires an app-owned `api_id`/`api_hash`, user awareness and consent, and
prohibits using Telegram data to train, fine-tune or deploy AI/ML systems:

- [TDLib authorization](https://core.telegram.org/tdlib/getting-started#user-authorization)
- [Creating a Telegram application](https://core.telegram.org/api/obtaining_api_id)
- [Telegram API Terms](https://core.telegram.org/api/terms)
- [TDLib logOut](https://core.telegram.org/tdlib/docs/classtd_1_1td__api_1_1log_out.html)

Real account authorization requires separate owner approval, a platform-policy
review for the specific test account, and manual observation of the first
connection. It has not been performed by this change.
