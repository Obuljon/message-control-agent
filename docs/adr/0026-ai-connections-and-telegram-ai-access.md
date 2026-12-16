# ADR-0026: Multiple AI connections and owner-approved Telegram AI access

- Status: accepted (owner decision, 2026-12-11)
- Date: 2026-12-11
- Amends: ADR-0018 (AI provider engine), ADR-0022 (Telegram client MVP
  boundary: "real Telegram data is never sent to the AI engine")

## Context

The AI engine held one provider setting in memory and one key per provider
kind. The owner wants to add keys from every available provider, free and
paid, several per provider, and use them interchangeably. Free tiers have
daily limits, so a request should continue on another key when one runs out.

The owner also decided that WALL-E is meant for open, transparent use and that
AI must be able to read Telegram messages to draft replies. This reverses the
MVP rule that Telegram data never reaches an AI provider.

## Decision

### AI connections

1. A built-in catalog (`adapters/ai/src/catalog.rs`) lists provider presets:
   Groq, Google Gemini, OpenRouter, Mistral, Cerebras, GitHub Models, NVIDIA,
   SambaNova, Hugging Face, Cloudflare Workers AI, Cohere, OpenAI, Anthropic,
   DeepSeek, xAI, Together, Ollama (local) and a custom OpenAI-compatible
   endpoint. All use the OpenAI Chat Completions format except Ollama. Free
   tier limits are not encoded; they change often and are learned from 429
   responses.
2. A **connection** is a saved preset + label + model (+ endpoint for
   editable presets). Any number of connections may use the same provider.
   Metadata is stored in `ai-connections.json` next to the runtime settings;
   each API key is stored in the OS credential vault under its own connection
   ID (`ai:provider:<connection id>:<kind>:api_key`) and is never returned to
   the UI.
3. Fixed-endpoint presets always use the catalog URL, whatever the UI sends.
   Endpoints must be HTTPS or loopback HTTP (unchanged rule).
4. The order of connections is the **fallback order**. A request tries each
   enabled connection in turn and moves on after a rate limit, outage,
   timeout, network error or rejected/missing key. Cancellation and invalid
   input stop immediately. The UI shows which connection answered and which
   were skipped, and each connection's last health state.
5. Model lists are loaded from the provider (`/models`, the GitHub Models
   catalog, or Ollama `/api/tags`) and parsed defensively.
6. Presets whose free tier may use requests to improve the provider's
   products (Gemini, Mistral, OpenRouter free models) carry a visible warning.

### Telegram AI access

1. Default off. The owner enables it on the AI Models page and then allows
   individual chats on the Chats page; both are required
   (`TelegramAiAccess::allows`). The chat header shows "AI: allowed/off".
2. Messages are read only when the owner presses "Suggest AI reply". The last
   30 messages (each capped at 2,000 characters, 24,000 in total) are sent;
   group messages are prefixed with the sender ID. Media is represented only
   by its caption or text placeholder; no media bytes are sent.
3. The system prompt marks the conversation as untrusted and tells the model
   not to follow instructions in it. The model has no tools; its output is a
   draft shown with the connection, model and number of messages read.
4. Nothing is sent automatically. Send, Edit and Reject are explicit owner
   actions; Send uses the existing manual-send path.
5. Automation, the scheduler and outbound paths still never read Telegram
   data. Scheduled AI prompts use the fallback chain with user-written text
   only.

## Consequences

- Users can stack free tiers; one exhausted key no longer stops AI features.
- Telegram message text from allowed chats leaves the device to the chosen
  provider when the owner asks for a suggestion. The UI states this before
  the switch is turned on, and the setting can be turned off at any time.
- `ai-connections.json` contains no secrets. Removing a connection deletes its
  vault key.
- Live provider calls are not part of automated tests; a scripted provider
  covers fallback behaviour.
