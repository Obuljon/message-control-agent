//! Parallel AI connection pool (ADR-0036).
//!
//! Every enabled AI connection has its own capacity (`max_concurrent`). Each
//! request goes to the connection with the most free capacity; ties rotate
//! after the connection chosen last, so equal connections share the load. A
//! connection that fails with a fall-back error cools down and the request
//! moves to another free connection it has not tried yet. When every
//! connection is busy, a request waits (bounded) for one to become free.
//!
//! The pool holds no secrets and never calls a provider itself: the caller
//! passes the call, so the dispatch logic is tested offline with synthetic
//! providers.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use wall_e_adapter_ai::{AiProviderError, should_fall_back};

/// Longest wait for a free connection before a request gives up.
pub(crate) const AI_POOL_WAIT: Duration = Duration::from_secs(60);
/// Most provider calls in flight at once, whatever the capacities add up to.
pub(crate) const AI_POOL_MAX_IN_FLIGHT: usize = 16;
pub(crate) const MIN_CONCURRENT: u8 = 1;
pub(crate) const MAX_CONCURRENT: u8 = 8;
/// Longest wait for another job in the same chat to finish.
pub(crate) const CHAT_TURN_WAIT: Duration = Duration::from_secs(180);
pub(crate) const BUSY_MESSAGE: &str = "all AI connections were busy";

const RATE_LIMIT_COOLDOWN_SECONDS: u64 = 60;
const MAX_RETRY_AFTER_SECONDS: u64 = 3_600;
const UNREACHABLE_COOLDOWN_SECONDS: u64 = 30;
/// Waiting requests re-check this often, so an ended cooldown is noticed
/// without a release.
const RECHECK: Duration = Duration::from_secs(1);
const MAX_REQUEST_ID_CHARS: usize = 64;

pub(crate) fn default_max_concurrent() -> u8 {
    MIN_CONCURRENT
}

pub(crate) fn clamp_concurrent(value: u8) -> u8 {
    value.clamp(MIN_CONCURRENT, MAX_CONCURRENT)
}

fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// A connection resting after an error. `until_ms: None` lasts until the
/// owner edits or re-tests the connection (a rejected key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cooldown {
    pub(crate) until_ms: Option<i64>,
}

/// How long a connection rests after `error`; `None` means no rest (the
/// error is about this request, not the connection).
pub(crate) fn cooldown_for(error: &AiProviderError, now_ms: i64) -> Option<Cooldown> {
    let seconds = match error {
        AiProviderError::RateLimited { retry_after_seconds } => retry_after_seconds
            .unwrap_or(RATE_LIMIT_COOLDOWN_SECONDS)
            .clamp(1, MAX_RETRY_AFTER_SECONDS),
        AiProviderError::Network | AiProviderError::Timeout | AiProviderError::Unavailable => {
            UNREACHABLE_COOLDOWN_SECONDS
        }
        AiProviderError::Unauthorized | AiProviderError::CredentialRequired => {
            return Some(Cooldown { until_ms: None });
        }
        _ => return None,
    };
    let millis = i64::try_from(seconds * 1_000).unwrap_or(i64::MAX);
    Some(Cooldown { until_ms: Some(now_ms.saturating_add(millis)) })
}

struct Slot {
    capacity: u8,
    semaphore: Arc<Semaphore>,
}

/// Held for the whole provider call; dropping it (success, error, cancel or
/// panic) frees the capacity and wakes waiting requests.
pub(crate) struct PoolPermit {
    permits: Option<(OwnedSemaphorePermit, OwnedSemaphorePermit)>,
    released: Arc<Notify>,
}

impl std::fmt::Debug for PoolPermit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PoolPermit")
    }
}

impl Drop for PoolPermit {
    fn drop(&mut self) {
        self.permits.take();
        self.released.notify_waiters();
    }
}

#[derive(Debug)]
pub(crate) enum Pick<P> {
    Got(String, P),
    /// Every ready connection is at capacity (or the global cap is reached).
    Busy,
    /// Every candidate is cooling down; `next_ms` is when the first one
    /// becomes ready again, `None` if all wait for the owner.
    Cooling {
        next_ms: Option<i64>,
    },
}

pub(crate) struct AiPool {
    slots: HashMap<String, Slot>,
    cooldowns: HashMap<String, Cooldown>,
    last: Option<String>,
    global: Arc<Semaphore>,
    released: Arc<Notify>,
}

impl Default for AiPool {
    fn default() -> Self {
        Self::with_global_limit(AI_POOL_MAX_IN_FLIGHT)
    }
}

impl AiPool {
    pub(crate) fn with_global_limit(limit: usize) -> Self {
        Self {
            slots: HashMap::new(),
            cooldowns: HashMap::new(),
            last: None,
            global: Arc::new(Semaphore::new(limit)),
            released: Arc::new(Notify::new()),
        }
    }

    pub(crate) fn released(&self) -> Arc<Notify> {
        self.released.clone()
    }

    /// Creates the slot, or a fresh one when the capacity changed. Calls on
    /// the old slot keep their permits until they finish.
    fn ensure(&mut self, id: &str, capacity: u8) {
        let capacity = clamp_concurrent(capacity);
        if self.slots.get(id).is_none_or(|slot| slot.capacity != capacity) {
            self.slots.insert(
                id.to_owned(),
                Slot { capacity, semaphore: Arc::new(Semaphore::new(usize::from(capacity))) },
            );
        }
    }

    /// Picks the ready candidate with the most free capacity; ties go to the
    /// first one after the connection chosen last (round robin).
    /// `candidates` are `(id, capacity)` in priority order. A pinned request
    /// ignores cooldowns: the owner asked for that connection.
    pub(crate) fn try_acquire(
        &mut self,
        candidates: &[(String, u8)],
        ignore_cooldown: bool,
        now_ms: i64,
    ) -> Pick<PoolPermit> {
        self.cooldowns.retain(|_, cooldown| cooldown.until_ms.is_none_or(|until| until > now_ms));
        for (id, capacity) in candidates {
            self.ensure(id, *capacity);
        }
        let ready: Vec<&String> = candidates
            .iter()
            .map(|(id, _)| id)
            .filter(|id| ignore_cooldown || !self.cooldowns.contains_key(*id))
            .collect();
        if ready.is_empty() {
            let next_ms = candidates
                .iter()
                .filter_map(|(id, _)| self.cooldowns.get(id))
                .filter_map(|cooldown| cooldown.until_ms)
                .min();
            return Pick::Cooling { next_ms };
        }
        let start = self
            .last
            .as_ref()
            .and_then(|last| ready.iter().position(|id| *id == last))
            .map_or(0, |position| position + 1);
        let mut best: Option<(&String, usize)> = None;
        for offset in 0..ready.len() {
            let id = ready[(start + offset) % ready.len()];
            let free = self.slots.get(id).map_or(0, |slot| slot.semaphore.available_permits());
            if free > 0 && best.is_none_or(|(_, most)| free > most) {
                best = Some((id, free));
            }
        }
        let Some((id, _)) = best else {
            return Pick::Busy;
        };
        let Ok(global) = self.global.clone().try_acquire_owned() else {
            return Pick::Busy;
        };
        let Some(Ok(permit)) =
            self.slots.get(id).map(|slot| slot.semaphore.clone().try_acquire_owned())
        else {
            return Pick::Busy;
        };
        let id = id.clone();
        self.last = Some(id.clone());
        Pick::Got(
            id,
            PoolPermit { permits: Some((permit, global)), released: self.released.clone() },
        )
    }

    pub(crate) fn cool_down(&mut self, id: &str, cooldown: Cooldown) {
        self.cooldowns.insert(id.to_owned(), cooldown);
    }

    pub(crate) fn clear_cooldown(&mut self, id: &str) {
        if self.cooldowns.remove(id).is_some() {
            self.released.notify_waiters();
        }
    }

    pub(crate) fn cooldown(&self, id: &str, now_ms: i64) -> Option<Cooldown> {
        self.cooldowns
            .get(id)
            .copied()
            .filter(|cooldown| cooldown.until_ms.is_none_or(|until| until > now_ms))
    }

    /// Calls in flight on a connection.
    pub(crate) fn busy(&self, id: &str) -> u8 {
        self.slots.get(id).map_or(0, |slot| {
            let free = u8::try_from(slot.semaphore.available_permits()).unwrap_or(u8::MAX);
            slot.capacity.saturating_sub(free)
        })
    }

    /// Drops everything about a removed connection.
    pub(crate) fn forget(&mut self, id: &str) {
        self.slots.remove(id);
        self.cooldowns.remove(id);
    }
}

/// Cancellation tokens of the requests in flight, so one request can be
/// cancelled without touching the others.
#[derive(Clone, Default)]
pub(crate) struct RequestRegistry {
    tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
    next: Arc<AtomicU64>,
}

/// Unregisters the request when dropped.
pub(crate) struct RequestGuard {
    id: String,
    token: CancellationToken,
    tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl RequestGuard {
    pub(crate) fn token(&self) -> &CancellationToken {
        &self.token
    }
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.remove(&self.id);
        }
    }
}

impl RequestRegistry {
    /// Registers a request. `id` is chosen by the UI for requests it may
    /// cancel (playground); others get a generated one. `parent` cancels the
    /// request too (a scheduled task's own token).
    pub(crate) fn register(
        &self,
        id: Option<&str>,
        parent: Option<&CancellationToken>,
    ) -> Result<RequestGuard, String> {
        let id = match id {
            Some(id) => {
                if id.is_empty()
                    || id.chars().count() > MAX_REQUEST_ID_CHARS
                    || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Err("the AI request identifier is invalid".to_owned());
                }
                format!("ui-{id}")
            }
            None => format!("req-{}", self.next.fetch_add(1, Ordering::Relaxed)),
        };
        let token = parent.map_or_else(CancellationToken::new, CancellationToken::child_token);
        let mut tokens =
            self.tokens.lock().map_err(|_| "AI request state is unavailable".to_owned())?;
        if tokens.contains_key(&id) {
            return Err("this AI request is already running".to_owned());
        }
        tokens.insert(id.clone(), token.clone());
        Ok(RequestGuard { id, token, tokens: self.tokens.clone() })
    }

    /// Cancels one UI request by its ID, or every request when `id` is
    /// `None`. Returns how many were cancelled.
    pub(crate) fn cancel(&self, id: Option<&str>) -> usize {
        let Ok(tokens) = self.tokens.lock() else {
            return 0;
        };
        let wanted = id.map(|id| format!("ui-{id}"));
        let mut cancelled = 0;
        for (key, token) in tokens.iter() {
            if wanted.as_ref().is_none_or(|wanted| wanted == key) {
                token.cancel();
                cancelled += 1;
            }
        }
        cancelled
    }
}

/// One connection a request may use, with the caller's data for it.
#[derive(Debug, Clone)]
pub(crate) struct Candidate<C> {
    pub(crate) id: String,
    pub(crate) capacity: u8,
    pub(crate) payload: C,
}

#[derive(Debug)]
pub(crate) struct Dispatched<C, T> {
    pub(crate) value: T,
    pub(crate) chosen: Candidate<C>,
    /// Connections that failed first, with their errors.
    pub(crate) skipped: Vec<(Candidate<C>, AiProviderError)>,
    /// Time spent waiting for a free connection.
    pub(crate) waited_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DispatchError {
    /// No connection became free within the wait.
    Busy,
    Cancelled,
    NoConnection,
    /// Every remaining connection is resting after an error.
    CoolingDown,
    Invalid(String),
    Provider(AiProviderError),
}

#[derive(Debug)]
pub(crate) struct DispatchFailure<C> {
    pub(crate) error: DispatchError,
    pub(crate) skipped: Vec<(Candidate<C>, AiProviderError)>,
}

/// Runs one request through the pool: picks a free connection, calls it,
/// and on a fall-back error moves to another free connection not tried yet.
/// `load` returns the current candidates in priority order; a `pinned`
/// request has one candidate and never falls back.
pub(crate) async fn dispatch<C, T, L, F, Fut>(
    pool: &Mutex<AiPool>,
    mut load: L,
    pinned: bool,
    token: &CancellationToken,
    wait: Duration,
    mut call: F,
) -> Result<Dispatched<C, T>, DispatchFailure<C>>
where
    C: Clone,
    L: FnMut() -> Result<Vec<Candidate<C>>, String>,
    F: FnMut(&Candidate<C>) -> Fut,
    Fut: Future<Output = Result<T, AiProviderError>>,
{
    let mut tried: HashSet<String> = HashSet::new();
    let mut skipped: Vec<(Candidate<C>, AiProviderError)> = Vec::new();
    let mut waited = Duration::ZERO;
    macro_rules! fail {
        ($error:expr) => {
            return Err(DispatchFailure { error: $error, skipped })
        };
    }
    loop {
        let deadline = Instant::now() + wait;
        let (candidate, permit) = loop {
            if token.is_cancelled() {
                fail!(DispatchError::Cancelled);
            }
            let Ok(released) = pool.lock().map(|pool| pool.released()) else {
                fail!(DispatchError::Invalid("AI pool state is unavailable".to_owned()));
            };
            let notified = released.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let mut list = match load() {
                Ok(list) => list,
                Err(error) => fail!(DispatchError::Invalid(error)),
            };
            list.retain(|candidate| !tried.contains(&candidate.id));
            if list.is_empty() {
                match skipped.last() {
                    Some((_, error)) => {
                        let error = error.clone();
                        fail!(DispatchError::Provider(error));
                    }
                    None => fail!(DispatchError::NoConnection),
                }
            }
            let ids: Vec<(String, u8)> =
                list.iter().map(|candidate| (candidate.id.clone(), candidate.capacity)).collect();
            let now_ms = wall_clock_ms();
            let pick = match pool.lock() {
                Ok(mut pool) => pool.try_acquire(&ids, pinned, now_ms),
                Err(_) => fail!(DispatchError::Invalid("AI pool state is unavailable".to_owned())),
            };
            let resume = match pick {
                Pick::Got(id, permit) => match list.into_iter().find(|c| c.id == id) {
                    Some(candidate) => break (candidate, permit),
                    None => continue,
                },
                Pick::Busy => deadline,
                Pick::Cooling { next_ms: Some(next_ms) } => {
                    let rest = u64::try_from(next_ms.saturating_sub(now_ms)).unwrap_or_default();
                    let ready_at = Instant::now() + Duration::from_millis(rest);
                    if ready_at > deadline {
                        fail!(DispatchError::CoolingDown);
                    }
                    ready_at
                }
                Pick::Cooling { next_ms: None } => fail!(DispatchError::CoolingDown),
            };
            let now = Instant::now();
            if now >= deadline {
                fail!(DispatchError::Busy);
            }
            let pause = resume.min(now + RECHECK).min(deadline);
            tokio::select! {
                () = &mut notified => {}
                () = token.cancelled() => fail!(DispatchError::Cancelled),
                () = tokio::time::sleep_until(pause) => {}
            }
            waited += now.elapsed();
        };
        let result = tokio::select! {
            result = call(&candidate) => result,
            () = token.cancelled() => Err(AiProviderError::Cancelled),
        };
        drop(permit);
        let now_ms = wall_clock_ms();
        match result {
            Ok(value) => {
                if let Ok(mut pool) = pool.lock() {
                    pool.clear_cooldown(&candidate.id);
                }
                let waited_ms = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX);
                return Ok(Dispatched { value, chosen: candidate, skipped, waited_ms });
            }
            Err(AiProviderError::Cancelled) => fail!(DispatchError::Cancelled),
            Err(error) => {
                if let Some(cooldown) = cooldown_for(&error, now_ms)
                    && let Ok(mut pool) = pool.lock()
                {
                    pool.cool_down(&candidate.id, cooldown);
                }
                if pinned || !should_fall_back(&error) {
                    skipped.push((candidate, error.clone()));
                    fail!(DispatchError::Provider(error));
                }
                tried.insert(candidate.id.clone());
                skipped.push((candidate, error));
            }
        }
    }
}

/// Chats with an AI job in flight, so two jobs (two connections) never
/// answer the same person at once (ADR-0036).
#[derive(Default)]
pub(crate) struct ChatSlots {
    inner: Arc<ChatInner>,
}

#[derive(Default)]
struct ChatInner {
    busy: Mutex<HashSet<String>>,
    released: Notify,
}

/// The right to work in one chat; released when dropped.
pub(crate) struct ChatTurn {
    key: String,
    inner: Arc<ChatInner>,
}

impl Drop for ChatTurn {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.inner.busy.lock() {
            busy.remove(&self.key);
        }
        self.inner.released.notify_waiters();
    }
}

impl ChatSlots {
    /// Waits until no other job works in `key`, then takes it.
    pub(crate) async fn take(&self, key: &str, wait: Duration) -> Result<ChatTurn, &'static str> {
        let deadline = Instant::now() + wait;
        loop {
            let notified = self.inner.released.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut busy = self.inner.busy.lock().map_err(|_| "chat state is unavailable")?;
                if busy.insert(key.to_owned()) {
                    return Ok(ChatTurn { key: key.to_owned(), inner: self.inner.clone() });
                }
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Err("another reply to this chat is still being prepared");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    fn candidates(ids: &[&str]) -> Vec<Candidate<()>> {
        ids.iter().map(|id| Candidate { id: (*id).to_owned(), capacity: 1, payload: () }).collect()
    }

    fn ids(list: &[Candidate<()>]) -> Vec<(String, u8)> {
        list.iter().map(|c| (c.id.clone(), c.capacity)).collect()
    }

    #[test]
    fn simultaneous_requests_use_different_connections() {
        let mut pool = AiPool::default();
        let list = ids(&candidates(&["a", "b", "c"]));
        let mut held = Vec::new();
        let mut used = HashSet::new();
        for _ in 0..3 {
            match pool.try_acquire(&list, false, 0) {
                Pick::Got(id, permit) => {
                    used.insert(id);
                    held.push(permit);
                }
                other => panic!("expected a free connection, got {other:?}"),
            }
        }
        assert_eq!(used.len(), 3);
        assert!(matches!(pool.try_acquire(&list, false, 0), Pick::Busy));
        assert_eq!(pool.busy("a") + pool.busy("b") + pool.busy("c"), 3);
        held.clear();
        assert_eq!(pool.busy("a") + pool.busy("b") + pool.busy("c"), 0);
    }

    #[test]
    fn sequential_requests_spread_evenly() {
        let mut pool = AiPool::default();
        let list = ids(&candidates(&["a", "b", "c"]));
        let mut counts: HashMap<String, usize> = HashMap::new();
        for _ in 0..30 {
            let Pick::Got(id, permit) = pool.try_acquire(&list, false, 0) else {
                panic!("an idle pool must have a free connection");
            };
            *counts.entry(id).or_default() += 1;
            drop(permit);
        }
        assert_eq!(counts.values().copied().collect::<Vec<_>>(), vec![10, 10, 10]);
    }

    #[test]
    fn the_least_loaded_connection_is_chosen_first() {
        let mut pool = AiPool::default();
        let list = vec![("small".to_owned(), 1), ("big".to_owned(), 3)];
        let Pick::Got(first, _a) = pool.try_acquire(&list, false, 0) else { panic!() };
        assert_eq!(first, "big");
        let Pick::Got(second, _b) = pool.try_acquire(&list, false, 0) else { panic!() };
        // big has 2 free, small 1.
        assert_eq!(second, "big");
        let Pick::Got(third, _c) = pool.try_acquire(&list, false, 0) else { panic!() };
        // Both have 1 free: the tie goes to the one after big, which is small.
        assert_eq!(third, "small");
    }

    #[test]
    fn the_global_cap_bounds_all_calls() {
        let mut pool = AiPool::with_global_limit(2);
        let list = ids(&candidates(&["a", "b", "c"]));
        let _a = pool.try_acquire(&list, false, 0);
        let _b = pool.try_acquire(&list, false, 0);
        assert!(matches!(pool.try_acquire(&list, false, 0), Pick::Busy));
    }

    #[test]
    fn cooldowns_follow_the_error_kind() {
        let limited = AiProviderError::RateLimited { retry_after_seconds: None };
        assert_eq!(cooldown_for(&limited, 1_000), Some(Cooldown { until_ms: Some(61_000) }));
        let told = AiProviderError::RateLimited { retry_after_seconds: Some(7) };
        assert_eq!(cooldown_for(&told, 0), Some(Cooldown { until_ms: Some(7_000) }));
        assert_eq!(
            cooldown_for(&AiProviderError::Network, 0),
            Some(Cooldown { until_ms: Some(30_000) })
        );
        assert_eq!(
            cooldown_for(&AiProviderError::Unauthorized, 0),
            Some(Cooldown { until_ms: None })
        );
        assert_eq!(cooldown_for(&AiProviderError::InvalidResponse, 0), None);
        assert_eq!(cooldown_for(&AiProviderError::Cancelled, 0), None);
    }

    #[test]
    fn a_cooling_connection_is_skipped_until_its_cooldown_ends() {
        let mut pool = AiPool::default();
        let list = ids(&candidates(&["a", "b"]));
        pool.cool_down("a", Cooldown { until_ms: Some(5_000) });
        for _ in 0..3 {
            let Pick::Got(id, _permit) = pool.try_acquire(&list, false, 1_000) else { panic!() };
            assert_eq!(id, "b");
        }
        let only_a = vec![("a".to_owned(), 1)];
        assert!(matches!(
            pool.try_acquire(&only_a, false, 1_000),
            Pick::Cooling { next_ms: Some(5_000) }
        ));
        // A pinned request (connection test) may still use it.
        assert!(matches!(pool.try_acquire(&only_a, true, 1_000), Pick::Got(..)));
        assert!(matches!(pool.try_acquire(&only_a, false, 5_000), Pick::Got(..)));
        pool.cool_down("a", Cooldown { until_ms: None });
        assert!(matches!(
            pool.try_acquire(&only_a, false, i64::MAX - 1),
            Pick::Cooling { next_ms: None }
        ));
        pool.clear_cooldown("a");
        assert!(matches!(pool.try_acquire(&only_a, false, 0), Pick::Got(..)));
    }

    #[test]
    fn a_changed_capacity_takes_effect() {
        let mut pool = AiPool::default();
        let one = [("a".to_owned(), 1)];
        let two = [("a".to_owned(), 2)];
        let _held = pool.try_acquire(&one, false, 0);
        assert!(matches!(pool.try_acquire(&one, false, 0), Pick::Busy));
        let _raised = pool.try_acquire(&two, false, 0);
        assert!(matches!(_raised, Pick::Got(..)));
        // Out-of-range capacities are clamped to 1-8.
        let zero = [("z".to_owned(), 0)];
        let _z = pool.try_acquire(&zero, false, 0);
        assert!(matches!(_z, Pick::Got(..)));
        assert!(matches!(pool.try_acquire(&zero, false, 0), Pick::Busy));
        let many = [("m".to_owned(), 200)];
        let held: Vec<_> = (0..8).map(|_| pool.try_acquire(&many, false, 0)).collect();
        assert!(held.iter().all(|pick| matches!(pick, Pick::Got(..))));
        assert!(matches!(pool.try_acquire(&many, false, 0), Pick::Busy));
    }

    #[tokio::test]
    async fn parallel_requests_run_on_separate_connections() {
        let pool = Mutex::new(AiPool::default());
        let list = candidates(&["a", "b", "c"]);
        let in_flight = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let token = CancellationToken::new();
        let run = || {
            dispatch(
                &pool,
                || Ok(list.clone()),
                false,
                &token,
                Duration::from_secs(5),
                |candidate: &Candidate<()>| {
                    let id = candidate.id.clone();
                    let in_flight = &in_flight;
                    let peak = &peak;
                    async move {
                        let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        in_flight.fetch_sub(1, Ordering::SeqCst);
                        Ok::<_, AiProviderError>(id)
                    }
                },
            )
        };
        let (a, b, c) = tokio::join!(run(), run(), run());
        let used: HashSet<String> =
            [a.unwrap().value, b.unwrap().value, c.unwrap().value].into_iter().collect();
        assert_eq!(used.len(), 3);
        assert_eq!(peak.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_request_waits_for_a_free_connection() {
        let pool = Mutex::new(AiPool::default());
        let list = candidates(&["a", "b"]);
        let token = CancellationToken::new();
        let run = || {
            dispatch(
                &pool,
                || Ok(list.clone()),
                false,
                &token,
                Duration::from_secs(5),
                |_candidate: &Candidate<()>| async {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    Ok::<_, AiProviderError>(())
                },
            )
        };
        let (a, b, c) = tokio::join!(run(), run(), run());
        let waits = [a.unwrap().waited_ms, b.unwrap().waited_ms, c.unwrap().waited_ms];
        assert_eq!(waits.iter().filter(|waited| **waited == 0).count(), 2);
        assert!(waits.iter().any(|waited| *waited >= 50));
    }

    #[tokio::test]
    async fn a_rate_limited_connection_hands_the_request_on() {
        let pool = Mutex::new(AiPool::default());
        let list = candidates(&["limited", "ok"]);
        let token = CancellationToken::new();
        let call = |candidate: &Candidate<()>| {
            let limited = candidate.id == "limited";
            async move {
                if limited {
                    Err(AiProviderError::RateLimited { retry_after_seconds: Some(60) })
                } else {
                    Ok("answer")
                }
            }
        };
        let first = dispatch(&pool, || Ok(list.clone()), false, &token, Duration::ZERO, call)
            .await
            .unwrap();
        assert_eq!(first.chosen.id, "ok");
        assert_eq!(first.skipped.len(), 1);
        assert!(pool.lock().unwrap().cooldown("limited", wall_clock_ms()).is_some());
        // The next request does not try the resting connection at all.
        for _ in 0..3 {
            let next = dispatch(&pool, || Ok(list.clone()), false, &token, Duration::ZERO, call)
                .await
                .unwrap();
            assert_eq!(next.chosen.id, "ok");
            assert!(next.skipped.is_empty());
        }
    }

    #[tokio::test]
    async fn a_pinned_request_never_falls_back() {
        let pool = Mutex::new(AiPool::default());
        let token = CancellationToken::new();
        let failure = dispatch(
            &pool,
            || Ok(candidates(&["pinned"])),
            true,
            &token,
            Duration::ZERO,
            |_c: &Candidate<()>| async { Err::<(), _>(AiProviderError::Unauthorized) },
        )
        .await
        .unwrap_err();
        assert_eq!(failure.error, DispatchError::Provider(AiProviderError::Unauthorized));
        assert_eq!(failure.skipped.len(), 1);
        // A successful re-test clears the owner-only cooldown.
        dispatch(
            &pool,
            || Ok(candidates(&["pinned"])),
            true,
            &token,
            Duration::ZERO,
            |_c: &Candidate<()>| async { Ok::<_, AiProviderError>(()) },
        )
        .await
        .unwrap();
        assert!(pool.lock().unwrap().cooldown("pinned", wall_clock_ms()).is_none());
    }

    #[tokio::test]
    async fn waiting_too_long_gives_up_without_leaking_capacity() {
        let pool = Mutex::new(AiPool::default());
        let list = candidates(&["only"]);
        let token = CancellationToken::new();
        let slow = dispatch(
            &pool,
            || Ok(list.clone()),
            false,
            &token,
            Duration::from_secs(5),
            |_c: &Candidate<()>| async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                Ok::<_, AiProviderError>(())
            },
        );
        let impatient = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            dispatch(
                &pool,
                || Ok(list.clone()),
                false,
                &token,
                Duration::from_millis(50),
                |_c: &Candidate<()>| async { Ok::<_, AiProviderError>(()) },
            )
            .await
        };
        let (slow, impatient) = tokio::join!(slow, impatient);
        assert!(slow.is_ok());
        assert_eq!(impatient.unwrap_err().error, DispatchError::Busy);
        assert_eq!(pool.lock().unwrap().busy("only"), 0);
    }

    #[tokio::test]
    async fn every_connection_failing_reports_the_last_error() {
        let pool = Mutex::new(AiPool::default());
        let token = CancellationToken::new();
        let failure = dispatch(
            &pool,
            || Ok(candidates(&["a", "b"])),
            false,
            &token,
            Duration::ZERO,
            |_c: &Candidate<()>| async { Err::<(), _>(AiProviderError::InvalidResponse) },
        )
        .await
        .unwrap_err();
        assert_eq!(failure.error, DispatchError::Provider(AiProviderError::InvalidResponse));
        assert_eq!(failure.skipped.len(), 2);
        let none = dispatch(
            &pool,
            || Ok(Vec::<Candidate<()>>::new()),
            false,
            &token,
            Duration::ZERO,
            |_c: &Candidate<()>| async { Ok::<_, AiProviderError>(()) },
        )
        .await
        .unwrap_err();
        assert_eq!(none.error, DispatchError::NoConnection);
    }

    #[tokio::test]
    async fn cancelling_one_request_leaves_the_others_running() {
        let pool = Mutex::new(AiPool::default());
        let registry = RequestRegistry::default();
        let list = candidates(&["a", "b"]);
        let first = registry.register(Some("playground-1"), None).unwrap();
        let second = registry.register(None, None).unwrap();
        assert!(registry.register(Some("playground-1"), None).is_err());
        assert!(registry.register(Some("bad id!"), None).is_err());
        let slow = |_c: &Candidate<()>| async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            Ok::<_, AiProviderError>(())
        };
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert_eq!(registry.cancel(Some("playground-1")), 1);
        };
        let (one, two, ()) = tokio::join!(
            dispatch(&pool, || Ok(list.clone()), false, first.token(), Duration::ZERO, slow),
            dispatch(&pool, || Ok(list.clone()), false, second.token(), Duration::ZERO, slow),
            cancel,
        );
        assert_eq!(one.unwrap_err().error, DispatchError::Cancelled);
        assert!(two.is_ok());
        {
            let pool = pool.lock().unwrap();
            assert_eq!(pool.busy("a") + pool.busy("b"), 0);
        }
        // Without an ID (emergency stop) every request is cancelled.
        assert_eq!(registry.cancel(None), 2);
        assert!(second.token().is_cancelled());
        drop((first, second));
        assert_eq!(registry.cancel(None), 0);
    }

    #[tokio::test]
    async fn a_parent_token_cancels_the_request() {
        let registry = RequestRegistry::default();
        let parent = CancellationToken::new();
        let guard = registry.register(None, Some(&parent)).unwrap();
        parent.cancel();
        assert!(guard.token().is_cancelled());
    }

    #[tokio::test]
    async fn one_chat_runs_one_job_at_a_time() {
        let slots = ChatSlots::default();
        let order = Mutex::new(Vec::new());
        let job = |name: &'static str, delay: u64| {
            let slots = &slots;
            let order = &order;
            async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                let _turn = slots.take("acct:chat", Duration::from_secs(5)).await.unwrap();
                order.lock().unwrap().push(format!("{name} start"));
                tokio::time::sleep(Duration::from_millis(60)).await;
                order.lock().unwrap().push(format!("{name} end"));
            }
        };
        let other = async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            // A different chat is not held up.
            let _turn = slots.take("acct:other", Duration::ZERO).await.unwrap();
        };
        tokio::join!(job("first", 0), job("second", 10), other);
        assert_eq!(
            order.into_inner().unwrap(),
            vec!["first start", "first end", "second start", "second end"]
        );
        let _held = slots.take("acct:chat", Duration::from_secs(1)).await.unwrap();
        assert!(slots.take("acct:chat", Duration::from_millis(20)).await.is_err());
    }
}
