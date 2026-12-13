# ADR-0036: Parallel AI connection pool (load balancing across all connections)

- Status: proposed (owner decision, 2026-12-13; review pending)
- Date: 2026-12-13
- Amends: ADR-0018 (single active-request cancellation slot), ADR-0027
  (automatic replies use the fallback chain), ADR-0034 (conversation tasks)

## Context

The owner connects several AI connections so that several people can be
answered at the same time. Today `AiRuntime` holds one global
`active_request: Arc<Mutex<Option<CancellationToken>>>`. `begin_request()`
fails with "another AI request is already running" while any request runs, so
only one AI call exists at a time regardless of how many connections are
enabled. Automatic replies retry 3 times every 5 s (`AI_BUSY_RETRIES`) and then
fail. `complete_with_fallback` always starts from the first enabled
connection, so connection #1 takes all the load and the others are used only
after an error.

The owner wants all enabled connections to work together, like horses pulling
one cart: each new request goes to a connection that is free, so N
connections serve N people in parallel.

## Alternatives

1. Keep the global lock, raise retries. Rejected: still one request at a time.
2. Send every request to all connections and take the fastest answer
   ("race"). Rejected as the default: N× token cost and N× faster quota
   exhaustion. May return later as an opt-in setting.
3. Per-connection capacity with a least-loaded dispatcher. Selected.

## Decision

1. **Per-connection capacity.** `AiConnection` gains
   `max_concurrent: u8` (1–8, default 1; serde default keeps old stores
   valid). The runtime keeps one `Arc<tokio::sync::Semaphore>` per
   connection id, rebuilt when connections or capacities change. A connection
   that is disabled, removed or retired has no semaphore.
2. **Dispatcher (least-loaded, then round-robin).** A new `AiPool` in the
   desktop composition layer chooses the connection for each request:
   - candidates = enabled connections not in cooldown (point 4);
   - pick the one with the most free permits (`available_permits`); ties go
     to the next connection after the last one chosen (round-robin cursor),
     so equal connections share the load evenly;
   - acquire the permit with `try_acquire_owned`; the permit is held for the
     whole provider call and released on drop (success, error, cancel, panic).
3. **Waiting when all are busy.** If no permit is free, the request waits on a
   `tokio::sync::Notify` signalled whenever a permit is released, up to
   `AI_POOL_WAIT` (60 s). Waiting respects the request's cancellation token
   and the automation gate. On timeout the automatic reply is logged as
   Skipped ("all AI connections were busy"). `AI_BUSY_RETRIES` is removed.
4. **Fallback inside the pool.** If the chosen connection fails with an error
   for which `should_fall_back` is true, its permit is released, the
   connection goes into cooldown, and the request is dispatched again to
   another free connection, never to one already tried for this request.
   Cooldown: `RateLimited` 60 s (or `Retry-After` if the provider sends it),
   `Unreachable` 30 s, `KeyRejected` until the owner edits or re-tests the
   connection. Cooldown is stored next to the existing `health` map and shown
   on the AI Models page.
5. **One reply per chat at a time.** `AutoReplies` and conversation tasks keep
   a `HashSet<chat_key>` of chats with an AI call in flight. A second job for
   the same chat waits for the first to finish (the debounce already merges
   bursts). Two connections never answer the same person at once.
6. **Cancellation.** The single cancellation slot is replaced by a registry
   `HashMap<RequestId, CancellationToken>`. Each request has its own token.
   The playground Stop button cancels only the playground request;
   `cancel_ai_request` without an id, the automation pause and the emergency
   stop cancel all in-flight requests.
7. **Pinned connection.** Calls with an explicit `connection_id` (connection
   test, playground with a chosen model) wait for a permit on that connection
   only and never fall back.
8. **Global cap.** A global semaphore `AI_POOL_MAX_IN_FLIGHT` (16) bounds total
   concurrent provider calls regardless of capacities, to protect the machine
   and the Telegram rate limits (ADR-0027 limits stay unchanged).
9. **Observability.** The reply log entry already records
   `connection_label`/`model`; add `waited_ms`. The AI Models page shows, per
   connection, busy/capacity (for example "1/1 busy") and cooldown remaining.

## Consequences

- N enabled connections with capacity 1 serve N people in parallel; load is
  spread evenly instead of always hitting connection #1.
- Free-tier keys stay safe at capacity 1; paid keys can be raised.
- Token use is unchanged per reply; total use grows only because more replies
  are actually sent instead of failing as "busy".
- Different people may be answered by different models, so tone can vary.
  The per-chat note and fixed rules (ADR-0030) keep behaviour consistent.
- Ordering is per chat only; replies to different people may finish in any
  order.

## Tests (offline, Mock provider)

- 3 connections × capacity 1, 3 simultaneous requests → 3 different
  connections used, all complete.
- 2 connections, 3 requests → third waits and completes after a release.
- Even spread: 30 sequential requests over 3 idle connections → 10 each.
- Rate-limited connection → request moves to another free connection; the
  limited one is skipped until cooldown ends.
- All busy past `AI_POOL_WAIT` → Skipped with reason, no panic, no leak of
  permits.
- Same chat twice → second call starts only after the first ends.
- Cancel one request → others continue; emergency stop → all cancelled.
- Old settings file without `max_concurrent` loads with capacity 1.

## Implementation notes (2026-12-13)

Where the implementation is more specific than the decision above:

- `apps/desktop/src-tauri/src/ai_pool.rs` holds `AiPool`, `dispatch`,
  `RequestRegistry` and `ChatSlots`. `dispatch` takes the provider call as a
  closure, so the tests use synthetic providers (the adapter has no Mock
  preset); no network, key or real message is used.
- Semaphores are created lazily for the connections a request may use and
  replaced when a capacity changes; calls already running on the old
  semaphore finish normally, so for that moment the connection may run more
  than its new capacity. A deleted connection's slot and cooldown are dropped.
- Cooldowns live in memory in the pool (not persisted) and are cleared by a
  successful call, by editing the connection, or by a successful test.
  `InvalidResponse`, `Rejected` and `Disabled` still move the request to the
  next connection but start no cooldown (they are about the request). A
  pinned request (connection test, playground with a chosen model) ignores
  the cooldown of its connection.
- When every remaining connection is cooling down and none is ready before
  the wait ends (or one waits for the owner), the request fails at once with
  "every AI connection is resting after an error" instead of waiting.
- Waiting requests also re-check every second, so an ended cooldown or a
  newly enabled connection is noticed without a release.
- The chat turn (point 5) is shared by automatic replies, conversation-task
  steps (start, step, follow-up) and replies sent after an owner decision.
  It is held from reading the history to sending, waits up to 180 s, and on
  timeout the job is skipped ("another reply to this chat is still being
  prepared").
- Request IDs chosen by the UI (playground) are validated (ASCII letters,
  digits, `-`, `_`, at most 64) and kept apart from generated IDs. Scheduled
  AI-prompt tasks run through the pool too; the task's own token cancels the
  request.
- `get_ai_pool_usage` returns busy, capacity and cooldown without reading
  the credential vault; the AI Models page refreshes it every 3 s while the
  connection list is shown. The playground answer also carries `waited_ms`.
- `AiProviderEngine::complete_with_fallback` stays in the adapter with its
  tests but the desktop app no longer uses it.
