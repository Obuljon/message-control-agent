# Building the Windows installer (ADR-0044)

The installer is built on GitHub Actions; no Windows computer is needed.

## Once: repository secrets

GitHub → repository **Settings → Secrets and variables → Actions → New
repository secret**:

| Name | Value |
|---|---|
| `WALLE_TELEGRAM_API_ID` | the Telegram API ID (the same number as in `.env`) |
| `WALLE_TELEGRAM_API_HASH` | the Telegram API hash |
| `WALLE_ARCHIVE_PASSWORD` | a new password, at least 12 characters, that protects the download |

Secret values are never shown in the logs.

## Each build

1. Commit and push the branch you want to build.
2. GitHub → **Actions → Windows installer → Run workflow**, choose the branch,
   press **Run workflow**.
3. Wait. The first run builds TDLib and can take one to two hours; later runs
   reuse it and take about 20–30 minutes.
4. Open the finished run and download the artifact **WALL-E-windows-x64**
   (a `.zip` that contains `WALL-E-windows-x64.7z`). It is kept for 3 days.
5. Open the `.7z` with 7-Zip (`7z x WALL-E-windows-x64.7z`) and the archive
   password. Inside is `WALL-E_0.1.0_x64-setup.exe`.
6. Send the `.exe` (or the `.7z` and the password through another channel)
   to the person directly. Do not publish it: it contains the Telegram API
   hash.

## On the Windows computer

1. Run `WALL-E_0.1.0_x64-setup.exe`. Windows may show "Windows protected your
   PC" because the installer is not signed: **More info → Run anyway**.
2. No administrator rights are needed; WALL-E installs for the current user
   and appears in the Start menu. If WebView2 is missing, the installer
   downloads it (internet needed).
3. Open WALL-E → **Accounts → Connect Telegram** and sign in with the QR code
   or the phone number. Then add an AI key on **AI Models**.

## If something fails

- Workflow fails at "Check required secrets": add the missing secret.
- Workflow fails while building TDLib or WALL-E: send the failing step's log.
- WALL-E starts but Telegram says the library is unavailable: the TDLib DLLs
  were not found; report it with the text shown on the Accounts page.
