---
name: walle-async-runtime
description: "Review or design WALL-E Tokio concurrency, cancellation, backpressure, restart recovery, and graceful shutdown."
---

# WALL-E async runtime

Use this skill for Tokio tasks, background loops, queues, connection managers,
timeouts, retries, cancellation, shutdown, sleep/resume recovery or concurrency
reviews in WALL-E.

## Structured concurrency

- Every spawned task has an owner, a bounded lifetime, a cancellation path and
  observable completion/error handling. Avoid detached tasks and unbounded
  `tokio::spawn` calls.
- Prefer a task group/supervisor shape: the runtime owns child tasks, propagates
  cancellation, waits for completion, and records failures without panicking the
  process.
- Do not call `tokio::spawn` from a synchronous desktop setup hook. Require an
  explicit runtime handle from the composition layer and test startup both
  outside and inside an existing Tokio context.
- Use `CancellationToken` or an equivalent explicit signal for coordinated
  shutdown. Child work must observe cancellation while waiting, polling, backing
  off and before external side effects.
- Do not hold `std::sync::Mutex`, database transactions or other blocking guards
  across `.await`. Use async-aware synchronization only when the state truly
  needs it, and keep lock scope small.

## Bounded work

- Bound channels, queue depth, message size, concurrency, retries, timeouts and
  provider budgets. Backpressure must be explicit: reject, defer, coalesce or
  apply bounded backoff rather than grow memory without limit.
- Use one serialized work queue per account/chat where ordering matters and a
  global/provider/account limit where rate or cost matters.
- Retry only definitive transient failures with jitter and `Retry-After`; never
  blindly retry unknown delivery or non-idempotent sends.
- Keep external I/O outside database transactions. Persist durable intent before
  sending and reconcile uncertain outcomes through the outbox/state machine.

## Graceful shutdown and recovery

- Shutdown order: stop accepting new work, cancel child tasks, finish or mark
  in-flight work according to its contract, flush durable state/logs, close
  resources, then exit. Do not claim work completed merely because the process
  stopped.
- Persist cursors, leases, task run state, retries and outbox intent needed for
  restart. On restart recover expired leases safely and do not replay historical
  events as new events or flood missed jobs.
- Handle sleep/resume, clock changes, network loss and permission revocation as
  normal state transitions. Recheck policy immediately before external effects.
- For desktop lifecycle changes, require a real application startup smoke test;
  process initialization and readiness must be verified separately from build
  and unit-test results.

## Tests and review

Inject clocks, cancellation signals, adapters, repositories and network clients.
Test cancellation during sleep, polling, retry backoff and before send; worker
failure supervision; queue saturation; duplicate events; lease expiry; restart;
unknown delivery; and shutdown with in-flight work. Avoid real sleeps and live
network calls in default tests.

For review output, identify task ownership, cancellation propagation, queue and
retry bounds, lock/transaction scope, failure semantics, restart behavior and
exact verification commands.
