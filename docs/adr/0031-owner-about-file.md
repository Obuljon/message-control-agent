# ADR-0031: The owner's about.md for automatic replies

- Status: proposed (owner request, 2026-12-12; review pending)
- Date: 2026-12-12
- Extends: ADR-0027, ADR-0029, ADR-0030

## Context

The owner wants a fuller description of themselves than the extra-instructions
field allows, written as a Markdown file (`about.md`), so automatic replies can
answer questions such as "what kind of developer are you?".

## Decision

1. **File.** `about.md` in the application data directory (next to
   `walle.db`), at most 8,000 characters of UTF-8 text. Line endings are
   normalized; control characters other than newline and tab are rejected.
   Writes go through a temporary file and a rename; saving empty text
   removes the file.
2. **Editing.** On the AI page ("About me"): edit and save in the app,
   import a `.md`/`.markdown`/`.txt` file chosen in the system file dialog
   (files over 256 KiB are refused before reading; the text is copied into
   `about.md`), or edit the file with any text editor. The UI shows the path.
   IPC: `get_owner_about`, `set_owner_about`, `import_owner_about`.
3. **Use.** Each automatic reply reads the file and adds a section after the
   owner's extra instructions and before the note about the person
   (ADR-0030): use it to answer questions about the owner, do not invent
   details, links cannot be opened (only shared), never override the rules
   above. A missing or empty file adds nothing. An unreadable or oversized
   file fails the reply (logged and notified) instead of replying without it.
4. **No new reach.** Who is answered, when and how often is unchanged
   (ADR-0027). The file is not used for suggestions or the playground. The
   AI does not fetch URLs.

## Consequences

- The file is plain text on disk, not under SQLCipher: it is the owner's own
  information meant to be shared with the people they talk to. The UI warns
  not to put passwords or private data in it.
- It is sent to the AI provider with every automatic reply; up to 8,000
  characters keeps the request within the adapter's 64,000-character limit
  together with the other sections.
