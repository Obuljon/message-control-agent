# Design patterns and architectural guidance

Status: required guidance, prepared during Phase -1 on 2026-12-06.

Patterns are tools, not goals. Before introducing one, state the problem it
solves, the simpler alternative considered and the test that proves its value.

## Approved patterns for WALL-E

### Ports and adapters

Use ports for storage, clock, keyring, messenger, AI provider and notification
boundaries. Adapters translate external behavior into normalized domain types.
The domain must not know SQLx, Tauri, HTTP, platform SDK or webview types.

### Use case / application service

Put one user-approved operation and its policy checks in a focused use case.
Commands should validate transport input, call the use case and map its result;
React components should not implement the use case.

### State machine

Use explicit enums and guarded transitions for task definitions, task runs,
outbox delivery, account connections and approval states. Persist transition
reason and revision where restart or auditability matters.

### Repository

Repositories expose domain-oriented operations, not generic SQL or raw database
handles. SQLx implementations own queries, migrations, transactions and row
mapping. Test repositories must enforce the same invariants as production.

### Transactional outbox

Persist an approved outbound action and its idempotency key atomically with the
state that caused it. Perform external sends outside the transaction, reconcile
unknown delivery, and retry only definitive transient failures.

### Command and event boundary

Commands represent validated requests from the UI. Events represent sanitized
backend state changes. Commands are not arbitrary execution; events are not a
second source of truth. Durable state remains in storage.

### Strategy / provider selection

Use for messenger and AI providers when multiple permitted implementations share
one contract. Capability and policy declarations are explicit; unknown
capabilities are denied. Do not use a provider abstraction to hide materially
different platform permissions.

### Builder or value object

Use for complex task definitions, provider configuration and bounded message
requests when construction invariants cannot be expressed clearly otherwise.
Builders must validate before producing a usable value; they must not silently
enable automation.

## Patterns to avoid by default

- Service locators and global mutable state: obscure ownership and testing.
- Generic `Value`/JSON plumbing: hides invalid states and weakens contracts.
- Repository-per-table without domain need: creates ceremony and leaks storage.
- Event buses for ordinary local calls: make control flow and failure handling
  difficult to reason about.
- Singleton runtimes: prefer explicitly managed application state.
- Inheritance-heavy UI or domain designs: prefer composition and small traits.
- LLM planning loops or arbitrary tools: task execution is a bounded state
  machine with explicit user approval.

## Pattern review questions

1. What concrete change or failure does the pattern address?
2. Which layer owns the state and invariant?
3. Can the behavior be tested without Tauri, a webview, a network or real data?
4. What happens on cancellation, restart, duplicate delivery or permission
   revocation?
5. What simpler design was rejected, and when should this pattern be removed?
