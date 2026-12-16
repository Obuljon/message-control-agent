# ADR-0025: Telegram photo and audio display

- Status: accepted. The metadata and inline-preview slice and the download
  slice (option B, see "Decision: download slice") are implemented.
- Date: 2026-12-11 (download slice accepted by the owner on 2026-12-11)
- Amends: ADR-0022. That ADR deferred binary media until a "secure platform
  file-selection and TDLib content contract is approved". This ADR defines the
  download contract. Upload stays out of scope.

## Context

Chats showed photos and voice/audio messages as text placeholders such as
`[Photo]`. The MVP docs excluded media, so adding it is a scope change, not a
bug fix.

The schema below was checked against TDLib's `td_api.tl` at source commit
`d18edaa`.

- **Inline thumbnail.** `minithumbnail {width, height, data:bytes}` is a JPEG
  that is "usually" at most 40×40px. It arrives inside the message, so no
  download is needed. It is present on `photo`, `video`, `animation`,
  `document` and `videoNote`, and on `audio` as `album_cover_minithumbnail`.
  The field is nullable, so not every message has one.
- **Stickers** have only a `thumbnail`. That is a file that must be downloaded.
- **Photo sizes.** `photo.sizes` lists `photoSize {type, photo:file, width,
  height}`. The full-size image is the largest entry.
- **Voice notes.** `voiceNote` provides `duration`, `mime_type` and `voice:file`.
  The MIME type is usually `audio/ogg` (Opus), sometimes `audio/mpeg` or
  `audio/mp4`. It also provides `waveform:bytes`, a ready-made waveform packed
  as 5-bit values, so no waveform library is needed.
- **Audio.** `audio` provides `duration`, `title`, `performer`, `file_name`,
  `mime_type` and `audio:file`.
- **Download API.** `downloadFile {file_id, priority, offset, limit,
  synchronous}` writes into TDLib's `files_directory`. `readFilePart` returns
  bytes from that cache. `deleteFile` removes a file from it.
- **Encryption.** `database_encryption_key` encrypts TDLib's databases only.
  Downloaded files are written to `files_directory` **unencrypted**. WALL-E sets
  that directory to `<account session dir>/files`.

## Decision: implemented slice

1. The adapter maps the following content types to typed `TelegramMedia`
   metadata: photo, voice note, audio, video, video note, animation, sticker and
   document. The metadata carries:
   - the file ID and size
   - width and height
   - duration
   - MIME type
   - audio title and performer
   - the minithumbnail
   - the decoded waveform, capped at 256 samples
   - `has_caption`

   Every field is optional. Malformed media degrades to a labeled placeholder
   and never fails the message or its history page.
2. Minithumbnails are accepted only if:
   - they decode as base64
   - they are no larger than 16 KiB
   - they start with the JPEG marker
   - each dimension is between 1 and 320
3. The IPC payload carries this metadata. It never includes a local file path.
4. The UI renders:
   - photos as a blurred, aspect-correct preview from the minithumbnail, using
     a `data:` URL that the existing CSP already allows
   - voice and audio as a compact player showing the TDLib waveform or a track
     bar, the duration and the size, with play disabled
   - video, video notes, GIFs, stickers and documents as labeled placeholders
5. `text` keeps the caption or the placeholder. Storage therefore continues to
   persist a readable body.

Nothing in this slice calls `downloadFile`.

## Decision required: download slice

Every option below writes plaintext media to disk for at least a moment,
because TDLib does not encrypt its file cache.

| Option | At rest | Cost |
|---|---|---|
| A. Keep TDLib's file cache (per account, inside the app data dir), cap its size with `optimizeStorage`, and delete it on logout | Plaintext indefinitely | Simplest |
| B. `downloadFile` → `readFilePart` → store in SQLCipher (new `message_media` table with a per-file and a total cap) → `deleteFile` right away | Plaintext for seconds | Database grows; needs a migration |
| C. Like B, but kept in memory only. The file is downloaded again on each open or play | Plaintext for seconds; nothing persisted | Bandwidth |

**Recommendation: B.** It keeps cached media under the SQLCipher boundary
(ADR-0010, ADR-0016). Storing a local path, as A would require, is not needed.

Every option shares the following rules:
- Downloads happen only on an explicit user action: opening a photo or pressing
  play. There is never automatic download.
- Bytes reach the webview as an IPC response and become a `blob:` URL. There is
  no Tauri asset protocol and no widening of the filesystem scope.
- The CSP must allow `blob:` in `img-src` and add `media-src blob:`.
- Media never reaches the AI provider engine, automation or outbound paths.

## Risks flagged for review

- **Opus playback.** Linux WebKitGTK plays Ogg/Opus only if the GStreamer
  plugins are installed. macOS WKWebView support for Ogg/Opus is unverified.
  The fallback would be transcoding in Rust, which needs new dependencies
  (`ogg` + `opus`, and the latter links libopus). None is added without owner
  review.
- **Live testing.** A live download test against a real account needs explicit
  owner approval, as live sign-in did.

## Decision: download slice (accepted)

The owner chose automatic photo display, playable voice/audio and saving
documents to disk. Video, video notes, GIFs and stickers remain placeholders.

1. **Storage: option B.** `downloadFile` runs asynchronously and WALL-E polls
   `getFile` with short requests, so the per-session request lock is never
   held for the whole transfer. After `readFilePart`, `deleteFile` removes
   TDLib's unencrypted copy on success and on failure (`cancelDownloadFile`
   first when the download did not finish).
2. Photo, voice and audio bytes are cached in the SQLCipher table
   `message_media` (migration `0003`), keyed by chat and message and bound to
   the account through the existing chat foreign key, so removing an account
   or chat removes its media. The cache is capped at 512 MiB and evicts
   least-recently-used entries.
3. **Limits.** Inline media is limited to 20 MiB, documents to 50 MiB. The
   limit is checked against TDLib's declared size before download, during
   polling and after decoding.
4. **No UI-supplied file IDs.** The IPC commands take account, chat and
   message IDs. Rust checks chat ownership in protected storage, re-reads the
   message with `getMessage` and derives the file ID from it.
   `plan_media_download` allows only photo/voice/audio inline and only
   documents for saving.
5. **Content types.** Photos must sniff as JPEG, PNG, WebP or GIF. Audio keeps
   its declared MIME type only if it is a well-formed `audio/*` type.
6. **Transport to the webview.** Bytes return as a binary IPC response and
   become `blob:` URLs held in a bounded in-memory cache. The CSP adds
   `blob:` to `img-src` and `media-src 'self' blob:`. There is no asset
   protocol and no filesystem scope.
7. **Automatic photo download** replaces the "explicit action only" rule for
   photos: a photo downloads when its bubble scrolls near the viewport. Audio
   still downloads only when the user presses play.
8. **Documents** are saved only after the user picks a path in the native
   save dialog (`tauri-plugin-dialog`, Rust side only; no JS permission is
   granted). The suggested file name is stripped of separators and control
   characters. Documents are not cached.

New dependency: `tauri-plugin-dialog` 2.x (official Tauri plugin; pulls in
`rfd` and `tauri-plugin-fs`). No frontend package is added.

Open risk: Ogg/Opus voice notes play on Linux only when the GStreamer Opus
plugins are installed; playback errors are shown in the bubble. No live
download test has been run against a real account.

## Addendum: chat profile photos

Chat list and chat header avatars show the chat's profile photo.

- `parse_chat` maps TDLib `chatPhotoInfo`: the small (160px) file ID, the
  photo's `remote.unique_id` (only `[A-Za-z0-9_-]`, at most 128 characters)
  and the inline minithumbnail. The file ID is never serialized to the UI.
- `get_telegram_chat_photo` checks chat ownership, re-reads the chat with
  `getChat` and downloads only the small photo (at most 1 MiB, must sniff as
  an image). TDLib's local copy is deleted as for message media.
- Photos are cached in the SQLCipher table `chat_photos` (migration `0004`),
  one row per chat, replaced when `unique_id` changes and removed with the
  chat or account. Photos without a `unique_id` are not cached.
- The UI shows the minithumbnail immediately, loads the photo when the row
  scrolls into view, and falls back to the title initial.
