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

## Owner-approved live test procedure

This procedure is not part of automated testing. Perform it only after the
owner has confirmed account eligibility, consent, Telegram API terms and the
security review for the test account.

1. Use an up-to-date Linux desktop session with Secret Service available. Do
   not paste API values, phone numbers, codes or passwords into logs or issue
   trackers.
2. Start the debug application from the same shell that sets the explicit
   gate. The environment variable is not enabled by ordinary `bun run tauri dev`:

   ```text
   WALLE_ENABLE_TELEGRAM_AUTHORIZATION=1 bun run tauri dev
   ```

3. Open Developer Tools and enter the `api_id` and `api_hash` belonging to the
   owner's Telegram application. The API hash is held in memory by the UI and
   is written only through the native credential vault when an authorization
   session starts. If an account-scoped hash is already in the vault, the hash
   field may remain empty.
4. Confirm the Developer Tools diagnostics show: `Authorization gate` enabled,
   protected storage available, credential vault available, native client
   verified, and runtime state `ready for authorization`. If any prerequisite
   is missing, stop and follow the displayed blocker; do not retry blindly.
5. Open Accounts → Telegram → Connect. Choose QR or Phone Number. QR must use
   the link returned by the managed TDLib client; phone authorization must
   advance through TDLib's returned phone, code and password states. WALL-E
   must show success only after TDLib reports `authorizationStateReady`.
6. Observe cancellation and logout behavior, then stop the app with its normal
   quit action. Confirm no authentication secret, QR link or personal message
   appears in logs. Do not enable messaging or AI processing as part of this
   authorization test.

If the gate is disabled, the expected result is an unavailable authorization
page with the exact prerequisite explanation. Readiness from the disposable
TDLib version probe does not authorize an account.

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
