//! Task drafts of the assistant (ADR-0038). The draft, not the chat, is the
//! source of truth: the AI and the owner only send patches, Rust applies
//! them, decides what is still missing and builds tasks that pass the same
//! `wall-e-core` validation as the Tasks page.

use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use wall_e_core::{
    AccountId, CheckInAnswerRule, CheckInDelivery, CheckInRecipient, MAX_CHECK_IN_RECIPIENTS,
    ScheduledTask, ScheduledTaskState, TaskAction, TaskId, TaskSchedule, TimeZoneId, UtcTimestamp,
};

/// At most this many drafts per request.
pub(crate) const MAX_DRAFTS: usize = 50;
const MAX_FIELD_CHARS: usize = 2_000;
const MAX_NAME_CHARS: usize = 120;
const MAX_QUERY_CHARS: usize = 128;
const MAX_CANDIDATES: usize = 8;

/// Defaults that match the Tasks page forms.
pub(crate) const DEFAULT_CHECK_AFTER: i64 = 180;
pub(crate) const DEFAULT_REMINDERS: i64 = 2;
pub(crate) const DEFAULT_REMINDER_INTERVAL: i64 = 120;
pub(crate) const DEFAULT_CLOSE_AFTER: i64 = 20;
pub(crate) const DEFAULT_MAX_MESSAGES: i64 = 10;
pub(crate) const DEFAULT_DURATION_HOURS: i64 = 72;
pub(crate) const DEFAULT_NUDGE_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DraftKind {
    /// Assignment and reminders (ADR-0037).
    CheckIn,
    /// AI conversation with one person (ADR-0034).
    Conversation,
    /// A desktop reminder for the owner.
    Notification,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Delivery {
    Group,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Repeat {
    Once,
    Daily,
    Weekly,
    Hourly,
}

/// The schedule as the owner says it, in the owner's local time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScheduleDraft {
    #[serde(default)]
    pub(crate) repeat: Option<Repeat>,
    /// `YYYY-MM-DD`, for a one-time task.
    #[serde(default)]
    pub(crate) date: Option<String>,
    /// `HH:MM`, 24-hour.
    #[serde(default)]
    pub(crate) time: Option<String>,
    /// 1 = Monday … 7 = Sunday.
    #[serde(default)]
    pub(crate) weekday: Option<i64>,
    #[serde(default)]
    pub(crate) every_hours: Option<i64>,
}

impl ScheduleDraft {
    fn merge(&mut self, patch: &ScheduleDraft) {
        if patch.repeat.is_some() {
            self.repeat = patch.repeat;
        }
        if patch.date.is_some() {
            self.date.clone_from(&patch.date);
        }
        if patch.time.is_some() {
            self.time.clone_from(&patch.time);
        }
        if patch.weekday.is_some() {
            self.weekday = patch.weekday;
        }
        if patch.every_hours.is_some() {
            self.every_hours = patch.every_hours;
        }
    }
}

/// A chat or person found by Telegram search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Candidate {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) username: Option<String>,
    pub(crate) last_message_ms: Option<i64>,
}

/// How a named person or group was resolved. Only Rust sets this; the AI
/// can only give a name to search for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub(crate) enum RefState {
    /// Not searched yet.
    Pending,
    Resolved {
        id: i64,
        name: String,
    },
    /// Several matches: the owner picks one in a choice card.
    Choose {
        candidates: Vec<Candidate>,
    },
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NameRef {
    pub(crate) query: String,
    #[serde(flatten)]
    pub(crate) state: RefState,
}

impl NameRef {
    fn pending(query: &str) -> Self {
        Self { query: query.to_owned(), state: RefState::Pending }
    }

    pub(crate) fn resolved(&self) -> Option<(i64, &str)> {
        match &self.state {
            RefState::Resolved { id, name } => Some((*id, name.as_str())),
            _ => None,
        }
    }
}

/// One task form being filled in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Draft {
    pub(crate) id: String,
    pub(crate) kind: Option<DraftKind>,
    pub(crate) name: String,
    pub(crate) schedule: ScheduleDraft,
    pub(crate) delivery: Option<Delivery>,
    pub(crate) group: Option<NameRef>,
    pub(crate) people: Vec<NameRef>,
    pub(crate) goal: String,
    /// Exact text (check-in message or conversation opening); empty lets
    /// the AI write it from the goal when the task runs.
    pub(crate) message: String,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) check_after_minutes: Option<i64>,
    pub(crate) reminders: Option<i64>,
    pub(crate) reminder_interval_minutes: Option<i64>,
    pub(crate) close_after_hours: Option<i64>,
    pub(crate) answer_rule: Option<CheckInAnswerRule>,
    pub(crate) max_messages: Option<i64>,
    pub(crate) duration_hours: Option<i64>,
    pub(crate) nudge_hours: Option<i64>,
    /// Where the draft came from, e.g. "Excel row 4".
    pub(crate) source: Option<String>,
    /// Group check-in for every member except the owner, administrators
    /// and bots; Rust fills `people` from the group's member list.
    #[serde(default)]
    pub(crate) everyone: bool,
    /// Whether `people` was filled from the member list for `everyone`.
    #[serde(default)]
    pub(crate) everyone_loaded: bool,
}

impl Draft {
    pub(crate) fn new(id: String) -> Self {
        Self {
            id,
            kind: None,
            name: String::new(),
            schedule: ScheduleDraft::default(),
            delivery: None,
            group: None,
            people: Vec::new(),
            goal: String::new(),
            message: String::new(),
            title: String::new(),
            body: String::new(),
            check_after_minutes: None,
            reminders: None,
            reminder_interval_minutes: None,
            close_after_hours: None,
            answer_rule: None,
            max_messages: None,
            duration_hours: None,
            nudge_hours: None,
            source: None,
            everyone: false,
            everyone_loaded: false,
        }
    }

    /// A group check-in for everyone whose member list is not loaded yet.
    pub(crate) fn wants_members(&self) -> bool {
        self.everyone
            && !self.everyone_loaded
            && self.kind == Some(DraftKind::CheckIn)
            && self.delivery == Some(Delivery::Group)
    }

    /// Names that still wait for a Telegram search.
    pub(crate) fn has_pending(&self) -> bool {
        self.wants_members()
            || self.group.as_ref().is_some_and(|group| group.state == RefState::Pending)
            || self.people.iter().any(|person| person.state == RefState::Pending)
    }
}

/// Field updates for one draft, from the AI or from the owner's form.
/// Unknown fields (for example a chat or user ID) are rejected: names are
/// only ever searched by Rust.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftPatch {
    /// An existing draft ID; omitted or "new" starts a new draft.
    #[serde(default)]
    pub(crate) draft: Option<String>,
    #[serde(default)]
    pub(crate) remove: bool,
    #[serde(default)]
    pub(crate) kind: Option<DraftKind>,
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) schedule: Option<ScheduleDraft>,
    #[serde(default)]
    pub(crate) delivery: Option<Delivery>,
    /// A group name to search for.
    #[serde(default)]
    pub(crate) group: Option<String>,
    /// Replaces the people (names or @usernames to search for).
    #[serde(default)]
    pub(crate) people: Option<Vec<String>>,
    /// Everyone in the group except the owner, administrators and bots.
    #[serde(default)]
    pub(crate) everyone: Option<bool>,
    #[serde(default)]
    pub(crate) add_people: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) remove_people: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) goal: Option<String>,
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) body: Option<String>,
    #[serde(default)]
    pub(crate) check_after_minutes: Option<i64>,
    #[serde(default)]
    pub(crate) reminders: Option<i64>,
    #[serde(default)]
    pub(crate) reminder_interval_minutes: Option<i64>,
    #[serde(default)]
    pub(crate) close_after_hours: Option<i64>,
    #[serde(default)]
    pub(crate) answer_rule: Option<CheckInAnswerRule>,
    #[serde(default)]
    pub(crate) max_messages: Option<i64>,
    #[serde(default)]
    pub(crate) duration_hours: Option<i64>,
    #[serde(default)]
    pub(crate) nudge_hours: Option<i64>,
}

fn clean_text(value: &str, max: usize) -> Result<String, String> {
    if value.chars().count() > max {
        return Err(format!("a text is longer than {max} characters"));
    }
    Ok(value
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .to_owned())
}

fn clean_query(value: &str) -> Result<String, String> {
    let query = clean_text(value, MAX_QUERY_CHARS)?.replace(['\n', '\t'], " ");
    if query.is_empty() {
        return Err("a person or group name is empty".to_owned());
    }
    Ok(query)
}

fn same_query(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

/// Applies one patch. Returns the touched draft ID (None when removed).
pub(crate) fn apply_patch(
    drafts: &mut Vec<Draft>,
    patch: &DraftPatch,
    next_id: &mut u32,
) -> Result<Option<String>, String> {
    let existing = patch.draft.as_deref().filter(|id| !id.is_empty() && *id != "new");
    let index = match existing {
        Some(id) => Some(
            drafts
                .iter()
                .position(|draft| draft.id == id)
                .ok_or_else(|| format!("there is no draft {id}"))?,
        ),
        None => None,
    };
    if patch.remove {
        let index = index.ok_or_else(|| "a removal must name a draft".to_owned())?;
        drafts.remove(index);
        return Ok(None);
    }
    let mut draft = match index {
        Some(index) => drafts[index].clone(),
        None => {
            if drafts.len() >= MAX_DRAFTS {
                return Err(format!("at most {MAX_DRAFTS} tasks can be prepared at once"));
            }
            *next_id = next_id.saturating_add(1);
            Draft::new(format!("d{next_id}"))
        }
    };
    if let Some(kind) = patch.kind
        && draft.kind != Some(kind)
    {
        draft.kind = Some(kind);
        // People are searched differently for each kind.
        reset_people(&mut draft);
    }
    if let Some(name) = &patch.name {
        draft.name = clean_text(name, MAX_NAME_CHARS)?.replace(['\n', '\t'], " ");
    }
    if let Some(schedule) = &patch.schedule {
        draft.schedule.merge(schedule);
    }
    if let Some(delivery) = patch.delivery
        && draft.delivery != Some(delivery)
    {
        draft.delivery = Some(delivery);
        reset_people(&mut draft);
    }
    if let Some(group) = &patch.group {
        let query = clean_query(group)?;
        if draft.group.as_ref().is_none_or(|known| !same_query(&known.query, &query)) {
            draft.group = Some(NameRef::pending(&query));
            reset_people(&mut draft);
        }
        if draft.delivery.is_none() {
            draft.delivery = Some(Delivery::Group);
        }
    }
    if let Some(everyone) = patch.everyone
        && everyone != draft.everyone
    {
        draft.everyone = everyone;
        draft.everyone_loaded = false;
        if everyone {
            // Rust loads the members; the AI or owner never lists them.
            draft.people.clear();
            if draft.delivery.is_none() {
                draft.delivery = Some(Delivery::Group);
            }
        }
    }
    if let Some(people) = &patch.people {
        let mut next = Vec::new();
        for query in people {
            let query = clean_query(query)?;
            // Keep a person already resolved under the same name.
            let kept = draft.people.iter().find(|person| same_query(&person.query, &query));
            if !next.iter().any(|person: &NameRef| same_query(&person.query, &query)) {
                next.push(kept.cloned().unwrap_or_else(|| NameRef::pending(&query)));
            }
        }
        draft.people = next;
    }
    if let Some(add) = &patch.add_people {
        for query in add {
            let query = clean_query(query)?;
            if !draft.people.iter().any(|person| same_query(&person.query, &query)) {
                draft.people.push(NameRef::pending(&query));
            }
        }
    }
    if let Some(remove) = &patch.remove_people {
        for query in remove {
            draft.people.retain(|person| {
                !same_query(&person.query, query)
                    && person.resolved().is_none_or(|(_, name)| !same_query(name, query))
            });
        }
    }
    if draft.people.len() > MAX_CHECK_IN_RECIPIENTS {
        return Err(format!("at most {MAX_CHECK_IN_RECIPIENTS} people fit in one task"));
    }
    for (field, value) in [
        (&mut draft.goal, &patch.goal),
        (&mut draft.message, &patch.message),
        (&mut draft.title, &patch.title),
        (&mut draft.body, &patch.body),
    ] {
        if let Some(value) = value {
            *field = clean_text(value, MAX_FIELD_CHARS)?;
        }
    }
    for (field, value) in [
        (&mut draft.check_after_minutes, patch.check_after_minutes),
        (&mut draft.reminders, patch.reminders),
        (&mut draft.reminder_interval_minutes, patch.reminder_interval_minutes),
        (&mut draft.close_after_hours, patch.close_after_hours),
        (&mut draft.max_messages, patch.max_messages),
        (&mut draft.duration_hours, patch.duration_hours),
        (&mut draft.nudge_hours, patch.nudge_hours),
    ] {
        if value.is_some() {
            *field = value;
        }
    }
    if patch.answer_rule.is_some() {
        draft.answer_rule = patch.answer_rule;
    }
    let id = draft.id.clone();
    match index {
        Some(index) => drafts[index] = draft,
        None => drafts.push(draft),
    }
    Ok(Some(id))
}

fn reset_people(draft: &mut Draft) {
    if draft.everyone {
        // The member list belongs to the old group or kind: load it again.
        draft.people.clear();
        draft.everyone_loaded = false;
        return;
    }
    for person in &mut draft.people {
        person.state = RefState::Pending;
    }
}

/// The owner picks one candidate of a choice card (or, for a name that was
/// not found, a chat chosen by hand that Rust has checked). `slot` is
/// "group" or the index of a person.
pub(crate) fn choose(draft: &mut Draft, slot: &str, candidate: Candidate) -> Result<(), String> {
    let target = if slot == "group" {
        draft.group.as_mut().ok_or_else(|| "this task has no group".to_owned())?
    } else {
        let index: usize = slot.parse().map_err(|_| "the choice is invalid".to_owned())?;
        draft.people.get_mut(index).ok_or_else(|| "the choice is invalid".to_owned())?
    };
    target.state = RefState::Resolved { id: candidate.id, name: candidate.name };
    if slot == "group" {
        reset_people(draft);
    }
    Ok(())
}

/// The candidates a slot currently offers, so a pick can be checked.
pub(crate) fn offered(draft: &Draft, slot: &str) -> Vec<Candidate> {
    let target = if slot == "group" {
        draft.group.as_ref()
    } else {
        slot.parse::<usize>().ok().and_then(|index| draft.people.get(index))
    };
    match target.map(|target| &target.state) {
        Some(RefState::Choose { candidates }) => candidates.clone(),
        _ => Vec::new(),
    }
}

/// Lower case, apostrophe variants folded, single spaces.
pub(crate) fn normalize(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('@')
        .to_lowercase()
        .replace(['ʻ', 'ʼ', '’', '‘', '`', '´'], "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a chat or member name matches what the owner wrote: every word
/// of the query starts a word of the name.
pub(crate) fn name_matches(query: &str, name: &str) -> bool {
    let query = normalize(query);
    let name = normalize(name);
    let words: Vec<&str> = name.split(' ').collect();
    !query.is_empty()
        && query.split(' ').all(|part| words.iter().any(|word| word.starts_with(part)))
}

/// Turns search results into a resolution: one match resolves, several
/// make a choice card, none is "not found". Rust never picks between
/// several matches.
pub(crate) fn resolution(mut found: Vec<Candidate>) -> RefState {
    found.dedup_by_key(|candidate| candidate.id);
    match found.len() {
        0 => RefState::NotFound,
        1 => {
            let only = found.remove(0);
            RefState::Resolved { id: only.id, name: only.name }
        }
        _ => {
            found.truncate(MAX_CANDIDATES);
            RefState::Choose { candidates: found }
        }
    }
}

/// Something the draft still needs, as Rust sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Missing {
    pub(crate) draft: String,
    pub(crate) field: &'static str,
    pub(crate) problem: String,
    /// The allowed values, quoted from the validator.
    pub(crate) allowed: Option<&'static str>,
    /// The owner answers in a choice card, not in text.
    pub(crate) choice: bool,
}

/// The owner's time zone as the window reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LocalZone {
    pub(crate) name: String,
    /// Minutes east of UTC.
    pub(crate) offset_minutes: i32,
}

impl LocalZone {
    pub(crate) fn offset(&self) -> UtcOffset {
        UtcOffset::from_whole_seconds(self.offset_minutes.clamp(-14 * 60, 14 * 60) * 60)
            .unwrap_or(UtcOffset::UTC)
    }
}

/// A task ready to be created, with what the report shows.
#[derive(Debug, Clone)]
pub(crate) struct Built {
    pub(crate) name: String,
    pub(crate) schedule: TaskSchedule,
    pub(crate) first_run: OffsetDateTime,
    pub(crate) action: TaskAction,
}

fn parse_time(value: &str) -> Option<Time> {
    let (hour, minute) = value.trim().split_once(':')?;
    Time::from_hms(hour.trim().parse().ok()?, minute.trim().parse().ok()?, 0).ok()
}

fn parse_date(value: &str) -> Option<Date> {
    let mut parts = value.trim().split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(year, Month::try_from(month).ok()?, day).ok()
}

const ALLOWED_REPEAT: &str = "once (a date and time), every day (a time), every week (a weekday \
                              and a time) or every N hours (1–168)";
const ALLOWED_TIME: &str = "HH:MM, 00:00–23:59";
const ALLOWED_DATE: &str = "a future date, YYYY-MM-DD";
const ALLOWED_WEEKDAY: &str = "1 = Monday … 7 = Sunday";

/// The schedule and first run in UTC, or what is missing.
fn build_schedule(
    draft: &ScheduleDraft,
    now: OffsetDateTime,
    zone: &LocalZone,
    out: &mut Problems,
) -> Option<(TaskSchedule, OffsetDateTime)> {
    let offset = zone.offset();
    let local_now = now.to_offset(offset);
    let Some(repeat) = draft.repeat else {
        out.push(("schedule", "when the task runs is not set".to_owned(), Some(ALLOWED_REPEAT)));
        return None;
    };
    let time = draft.time.as_deref().map(parse_time);
    let need_time = |out: &mut Vec<_>| match time {
        None => {
            out.push((
                "schedule.time",
                "the time of day is missing".to_owned(),
                Some(ALLOWED_TIME),
            ));
            None
        }
        Some(None) => {
            out.push(("schedule.time", "the time is not valid".to_owned(), Some(ALLOWED_TIME)));
            None
        }
        Some(Some(time)) => Some(time),
    };
    let next_at = |time: Time, step_days: i64, weekday: Option<u8>| {
        let mut date = local_now.date();
        loop {
            let at = PrimitiveDateTime::new(date, time).assume_offset(offset);
            let day_ok = weekday.is_none_or(|day| date.weekday().number_from_monday() == day);
            if day_ok && at > now + Duration::minutes(1) {
                return at;
            }
            date = date.next_day().unwrap_or(date);
            if step_days > 7 {
                return at;
            }
        }
    };
    match repeat {
        Repeat::Once => {
            let date = match draft.date.as_deref().map(parse_date) {
                Some(Some(date)) => Some(date),
                Some(None) => {
                    out.push((
                        "schedule.date",
                        "the date is not valid".to_owned(),
                        Some(ALLOWED_DATE),
                    ));
                    None
                }
                None => {
                    out.push((
                        "schedule.date",
                        "the date is missing".to_owned(),
                        Some(ALLOWED_DATE),
                    ));
                    None
                }
            };
            let time = need_time(out);
            let at = PrimitiveDateTime::new(date?, time?).assume_offset(offset);
            if at <= now {
                out.push((
                    "schedule.date",
                    "the time is already in the past".to_owned(),
                    Some(ALLOWED_DATE),
                ));
                return None;
            }
            let at_utc = UtcTimestamp::parse(&rfc3339(at)?).ok()?;
            Some((TaskSchedule::OneTime { at: at_utc }, at))
        }
        Repeat::Daily => {
            let time = need_time(out)?;
            Some((
                TaskSchedule::Daily { hour: time.hour(), minute: time.minute() },
                next_at(time, 1, None),
            ))
        }
        Repeat::Weekly => {
            let weekday = match draft.weekday {
                Some(day @ 1..=7) => u8::try_from(day).ok(),
                Some(_) => {
                    out.push((
                        "schedule.weekday",
                        "the weekday is not valid".to_owned(),
                        Some(ALLOWED_WEEKDAY),
                    ));
                    None
                }
                None => {
                    out.push((
                        "schedule.weekday",
                        "the weekday is missing".to_owned(),
                        Some(ALLOWED_WEEKDAY),
                    ));
                    None
                }
            };
            let time = need_time(out);
            let (weekday, time) = (weekday?, time?);
            Some((
                TaskSchedule::Weekly { weekday, hour: time.hour(), minute: time.minute() },
                next_at(time, 7, Some(weekday)),
            ))
        }
        Repeat::Hourly => {
            let hours = match draft.every_hours {
                Some(hours @ 1..=168) => hours,
                Some(_) => {
                    out.push((
                        "schedule.every_hours",
                        "the number of hours is out of range".to_owned(),
                        Some("1–168"),
                    ));
                    return None;
                }
                None => {
                    out.push((
                        "schedule.every_hours",
                        "how many hours apart is missing".to_owned(),
                        Some("1–168"),
                    ));
                    return None;
                }
            };
            let first = match time {
                Some(Some(time)) => next_at(time, 1, None),
                Some(None) => {
                    out.push((
                        "schedule.time",
                        "the time is not valid".to_owned(),
                        Some(ALLOWED_TIME),
                    ));
                    return None;
                }
                None => now + Duration::hours(hours),
            };
            Some((TaskSchedule::Interval { seconds: u64::try_from(hours).ok()? * 3_600 }, first))
        }
    }
}

pub(crate) fn rfc3339(at: OffsetDateTime) -> Option<String> {
    at.to_offset(UtcOffset::UTC)
        .replace_nanosecond(0)
        .ok()?
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}

fn number(
    value: Option<i64>,
    default: i64,
    range: std::ops::RangeInclusive<i64>,
    field: &'static str,
    allowed: &'static str,
    out: &mut Problems,
) -> Option<i64> {
    let value = value.unwrap_or(default);
    if range.contains(&value) {
        Some(value)
    } else {
        out.push((field, format!("{value} is out of range"), Some(allowed)));
        None
    }
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    line.chars().take(max).collect()
}

type Problems = Vec<(&'static str, String, Option<&'static str>)>;

fn ref_state(
    person: &NameRef,
    field: &'static str,
    out: &mut Problems,
    choices: &mut Vec<(&'static str, String)>,
) {
    match &person.state {
        RefState::Resolved { .. } => {}
        RefState::Pending => {
            out.push((field, format!("\"{}\" is still being searched", person.query), None));
        }
        RefState::Choose { .. } => {
            choices.push((field, format!("several chats match \"{}\"", person.query)));
        }
        RefState::NotFound => choices.push((field, format!("\"{}\" was not found", person.query))),
    }
}

/// Builds the task of a draft, or lists everything still missing.
pub(crate) fn build(
    draft: &Draft,
    account: Option<&AccountId>,
    zone: &LocalZone,
    now: OffsetDateTime,
) -> Result<Built, Vec<Missing>> {
    let mut out: Problems = Vec::new();
    let mut choices: Vec<(&'static str, String)> = Vec::new();
    let Some(kind) = draft.kind else {
        return Err(vec![Missing {
            draft: draft.id.clone(),
            field: "kind",
            problem: "the kind of task is not chosen".to_owned(),
            allowed: Some(
                "check_in (assignment with reminders), conversation (AI talks with one \
                           person) or notification (a reminder for you)",
            ),
            choice: false,
        }]);
    };
    let schedule = build_schedule(&draft.schedule, now, zone, &mut out);
    let telegram = kind != DraftKind::Notification;
    if telegram && account.is_none() {
        out.push(("account", "Telegram is not connected".to_owned(), None));
    }
    let action = match kind {
        DraftKind::Notification => {
            if draft.body.trim().is_empty() {
                out.push(("body", "the reminder text is empty".to_owned(), None));
            }
            let title = if draft.title.trim().is_empty() {
                first_line(&draft.body, 60)
            } else {
                draft.title.clone()
            };
            Some(TaskAction::Notification { title, body: draft.body.clone() })
        }
        DraftKind::Conversation => {
            match draft.people.len() {
                0 => out.push(("people", "who to talk with is missing".to_owned(), None)),
                1 => ref_state(&draft.people[0], "people", &mut out, &mut choices),
                _ => out.push((
                    "people",
                    "a conversation task is for one person; make one task per person".to_owned(),
                    None,
                )),
            }
            if draft.goal.trim().is_empty() {
                out.push((
                    "goal",
                    "what the conversation should achieve is missing".to_owned(),
                    None,
                ));
            }
            if draft.message.chars().count() > wall_e_core::MAX_MISSION_OPENING {
                out.push((
                    "message",
                    "the first message is too long".to_owned(),
                    Some("up to 1000 characters"),
                ));
            }
            let max = number(
                draft.max_messages,
                DEFAULT_MAX_MESSAGES,
                1..=30,
                "max_messages",
                "1–30",
                &mut out,
            );
            let duration = number(
                draft.duration_hours,
                DEFAULT_DURATION_HOURS,
                1..=168,
                "duration_hours",
                "1–168",
                &mut out,
            );
            let nudge = number(
                draft.nudge_hours,
                DEFAULT_NUDGE_HOURS,
                0..=72,
                "nudge_hours",
                "0 (off) or 1–72",
                &mut out,
            );
            if let (Some(nudge), Some(duration)) = (nudge, duration)
                && nudge > 0
                && nudge >= duration
            {
                out.push((
                    "nudge_hours",
                    "the follow-up must come before the task ends".to_owned(),
                    Some("shorter than the duration"),
                ));
            }
            match (draft.people.first().and_then(NameRef::resolved), account, max, duration, nudge)
            {
                (Some((id, name)), Some(account), Some(max), Some(duration), Some(nudge)) => {
                    Some(TaskAction::TelegramMission {
                        account_id: account.clone(),
                        chat_id: id.to_string(),
                        chat_title: name.to_owned(),
                        goal: draft.goal.clone(),
                        opening: draft.message.clone(),
                        max_messages: u8::try_from(max).unwrap_or(u8::MAX),
                        duration_hours: u16::try_from(duration).unwrap_or(u16::MAX),
                        nudge_hours: u16::try_from(nudge).unwrap_or(u16::MAX),
                    })
                }
                _ => None,
            }
        }
        DraftKind::CheckIn => {
            let delivery = match draft.delivery {
                None => {
                    out.push(("delivery", "where to send is not chosen".to_owned(), Some("group (one post with mentions in a group you administer) or direct (each person's own chat)")));
                    None
                }
                Some(Delivery::Direct) => Some(CheckInDelivery::Direct),
                Some(Delivery::Group) => match &draft.group {
                    None => {
                        out.push(("group", "which group is missing".to_owned(), None));
                        None
                    }
                    Some(group) => {
                        ref_state(group, "group", &mut out, &mut choices);
                        group.resolved().map(|(id, name)| CheckInDelivery::Group {
                            chat_id: id.to_string(),
                            chat_title: name.to_owned(),
                        })
                    }
                },
            };
            if draft.everyone && draft.delivery != Some(Delivery::Group) {
                out.push(("everyone", "\"everyone\" works only for a group".to_owned(), None));
            } else if draft.wants_members() {
                out.push(("people", "the group members are still being loaded".to_owned(), None));
            } else if draft.everyone && draft.people.is_empty() {
                out.push((
                    "people",
                    "the group has no members besides the owner, admins and bots".to_owned(),
                    None,
                ));
            } else if draft.people.is_empty() {
                out.push(("people", "the people are missing".to_owned(), Some("1–50 people")));
            }
            if draft.people.len() > MAX_CHECK_IN_RECIPIENTS {
                out.push((
                    "people",
                    format!("{} people is too many for one task", draft.people.len()),
                    Some("1–50 people; remove some or split the group into two tasks"),
                ));
            }
            for person in &draft.people {
                ref_state(person, "people", &mut out, &mut choices);
            }
            if draft.goal.trim().is_empty() {
                out.push(("goal", "what the people must do is missing".to_owned(), None));
            }
            let check = number(
                draft.check_after_minutes,
                DEFAULT_CHECK_AFTER,
                15..=1_440,
                "check_after_minutes",
                "15–1440 minutes",
                &mut out,
            );
            let reminders =
                number(draft.reminders, DEFAULT_REMINDERS, 0..=3, "reminders", "0–3", &mut out);
            let interval = number(
                draft.reminder_interval_minutes,
                DEFAULT_REMINDER_INTERVAL,
                15..=1_440,
                "reminder_interval_minutes",
                "15–1440 minutes",
                &mut out,
            );
            let close = number(
                draft.close_after_hours,
                DEFAULT_CLOSE_AFTER,
                1..=24,
                "close_after_hours",
                "1–24 hours",
                &mut out,
            );
            if let (Some(check), Some(reminders), Some(interval), Some(close)) =
                (check, reminders, interval, close)
                && check + (reminders - 1).max(0) * interval >= close * 60
            {
                out.push((
                    "close_after_hours",
                    "the check and every reminder must come before the report time".to_owned(),
                    Some("check + (reminders − 1) × interval < report hours × 60"),
                ));
            }
            let recipients: Option<Vec<CheckInRecipient>> = draft
                .people
                .iter()
                .map(|person| {
                    person
                        .resolved()
                        .map(|(id, name)| CheckInRecipient { user_id: id, name: name.to_owned() })
                })
                .collect();
            match (delivery, recipients, account, check, reminders, interval, close) {
                (
                    Some(delivery),
                    Some(recipients),
                    Some(account),
                    Some(check),
                    Some(reminders),
                    Some(interval),
                    Some(close),
                ) if !recipients.is_empty() => Some(TaskAction::TelegramCheckIn {
                    account_id: account.clone(),
                    delivery,
                    recipients,
                    goal: draft.goal.clone(),
                    message: draft.message.clone(),
                    check_after_minutes: u16::try_from(check).unwrap_or(u16::MAX),
                    reminders: u8::try_from(reminders).unwrap_or(u8::MAX),
                    reminder_interval_minutes: u16::try_from(interval).unwrap_or(u16::MAX),
                    answer_rule: draft.answer_rule.unwrap_or_default(),
                    close_after_hours: u8::try_from(close).unwrap_or(u8::MAX),
                }),
                _ => None,
            }
        }
    };
    let mut missing: Vec<Missing> = out
        .into_iter()
        .map(|(field, problem, allowed)| Missing {
            draft: draft.id.clone(),
            field,
            problem,
            allowed,
            choice: false,
        })
        .collect();
    missing.extend(choices.into_iter().map(|(field, problem)| Missing {
        draft: draft.id.clone(),
        field,
        problem,
        allowed: None,
        choice: true,
    }));
    if !missing.is_empty() {
        return Err(missing);
    }
    let (Some((schedule, first_run)), Some(action)) = (schedule, action) else {
        return Err(vec![Missing {
            draft: draft.id.clone(),
            field: "task",
            problem: "the task is incomplete".to_owned(),
            allowed: None,
            choice: false,
        }]);
    };
    let name = default_name(draft);
    // The same validation the Tasks page uses.
    let check = ScheduledTask {
        id: TaskId::new("draft-check").map_err(|_| Vec::new())?,
        name: name.clone(),
        schedule: schedule.clone(),
        action: action.clone(),
        state: ScheduledTaskState::Enabled,
        timezone: TimeZoneId::new(zone.name.clone()).map_err(|_| {
            vec![Missing {
                draft: draft.id.clone(),
                field: "timezone",
                problem: "the time zone is not valid".to_owned(),
                allowed: Some("Area/City, for example Asia/Tashkent"),
                choice: false,
            }]
        })?,
        next_due_at: None,
        revision: 0,
        created_at: UtcTimestamp::parse("2026-01-01T00:00:00Z").map_err(|_| Vec::new())?,
        updated_at: UtcTimestamp::parse("2026-01-01T00:00:00Z").map_err(|_| Vec::new())?,
    };
    if let Err(error) = check.validate() {
        return Err(vec![Missing {
            draft: draft.id.clone(),
            field: "task",
            problem: error.to_string(),
            allowed: None,
            choice: false,
        }]);
    }
    Ok(Built { name, schedule, first_run, action })
}

fn default_name(draft: &Draft) -> String {
    if !draft.name.trim().is_empty() {
        return draft.name.trim().to_owned();
    }
    let from = match draft.kind {
        Some(DraftKind::Notification) if !draft.title.trim().is_empty() => draft.title.as_str(),
        Some(DraftKind::Notification) => draft.body.as_str(),
        _ => draft.goal.as_str(),
    };
    let line = first_line(from, 60);
    if line.is_empty() { "Assistant task".to_owned() } else { line }
}

/// The next `count` run times of a built task.
pub(crate) fn next_runs(built: &Built, count: usize) -> Vec<OffsetDateTime> {
    let step = match built.schedule {
        TaskSchedule::OneTime { .. } => return vec![built.first_run],
        TaskSchedule::Interval { seconds } => {
            Duration::seconds(i64::try_from(seconds).unwrap_or(3_600))
        }
        TaskSchedule::Daily { .. } => Duration::days(1),
        TaskSchedule::Weekly { .. } => Duration::days(7),
    };
    (0..count).map(|index| built.first_run + step * i32::try_from(index).unwrap_or(0)).collect()
}

/// Telegram messages one run can send at most, and runs per day.
pub(crate) fn messages_per_day(built: &Built) -> u32 {
    let per_run = match &built.action {
        TaskAction::TelegramCheckIn { delivery, recipients, reminders, .. } => {
            let people = u32::try_from(recipients.len()).unwrap_or(u32::MAX);
            let sends = 1 + u32::from(*reminders);
            match delivery {
                CheckInDelivery::Group { .. } => people.div_ceil(20) * sends,
                CheckInDelivery::Direct => people * sends,
            }
        }
        TaskAction::TelegramMission { max_messages, .. } => u32::from(*max_messages),
        _ => 0,
    };
    let runs = match built.schedule {
        TaskSchedule::Interval { seconds } => {
            u32::try_from((86_400 / seconds.max(1)).max(1)).unwrap_or(24)
        }
        _ => 1,
    };
    per_run.saturating_mul(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> LocalZone {
        LocalZone { name: "Asia/Tashkent".to_owned(), offset_minutes: 300 }
    }

    /// 2026-12-13 10:00 in Tashkent (a Sunday).
    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_797_138_000).unwrap()
    }

    fn account() -> AccountId {
        AccountId::new("telegram-a").unwrap()
    }

    fn patch(json: serde_json::Value) -> DraftPatch {
        serde_json::from_value(json).unwrap()
    }

    fn resolved(name: &str, id: i64) -> NameRef {
        NameRef { query: name.to_owned(), state: RefState::Resolved { id, name: name.to_owned() } }
    }

    fn check_in_draft() -> Draft {
        let mut draft = Draft::new("d1".to_owned());
        draft.kind = Some(DraftKind::CheckIn);
        draft.delivery = Some(Delivery::Direct);
        draft.people = vec![resolved("Aziz Karimov", 11)];
        draft.goal = "Bugungi hisobotni yuboring.".to_owned();
        draft
    }

    #[test]
    fn a_missing_time_is_asked_and_daily_nine_is_valid() {
        let mut draft = check_in_draft();
        let missing = build(&draft, Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(missing[0].field, "schedule");
        assert!(missing[0].allowed.is_some());
        let mut drafts = vec![draft.clone()];
        let mut next = 1;
        apply_patch(
            &mut drafts,
            &patch(
                serde_json::json!({"draft": "d1", "schedule": {"repeat": "daily", "time": "9:00"}}),
            ),
            &mut next,
        )
        .unwrap();
        draft = drafts.remove(0);
        let built = build(&draft, Some(&account()), &zone(), now()).unwrap();
        assert_eq!(built.schedule, TaskSchedule::Daily { hour: 9, minute: 0 });
        // 10:00 already passed today, so the first run is tomorrow 09:00 local.
        assert_eq!(rfc3339(built.first_run).unwrap(), "2026-12-14T04:00:00Z");
        let runs = next_runs(&built, 3);
        assert_eq!(rfc3339(runs[2]).unwrap(), "2026-12-16T04:00:00Z");
    }

    #[test]
    fn out_of_range_values_quote_the_allowed_range() {
        let mut draft = check_in_draft();
        draft.schedule = ScheduleDraft {
            repeat: Some(Repeat::Daily),
            time: Some("09:00".into()),
            ..Default::default()
        };
        draft.reminders = Some(5);
        let missing = build(&draft, Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].field, "reminders");
        assert_eq!(missing[0].allowed, Some("0–3"));
    }

    #[test]
    fn ids_cannot_be_patched_and_names_stay_unresolved() {
        let with_id = serde_json::from_value::<DraftPatch>(
            serde_json::json!({"people": ["Aziz"], "chat_id": "42"}),
        );
        assert!(with_id.is_err());
        let mut drafts = Vec::new();
        let mut next = 0;
        let id = apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"kind": "conversation", "people": ["Aziz"], "goal": "x"})),
            &mut next,
        )
        .unwrap()
        .unwrap();
        assert_eq!(id, "d1");
        assert_eq!(drafts[0].people[0].state, RefState::Pending);
        assert!(drafts[0].has_pending());
    }

    #[test]
    fn several_matches_become_a_choice_and_the_owner_picks() {
        let found = vec![
            Candidate { id: 1, name: "Aziz Karimov".into(), username: None, last_message_ms: None },
            Candidate {
                id: 2,
                name: "Aziz Tursunov".into(),
                username: Some("aziz_t".into()),
                last_message_ms: None,
            },
            Candidate { id: 3, name: "Azizbek".into(), username: None, last_message_ms: None },
        ];
        let mut draft = check_in_draft();
        draft.people[0].state = resolution(found);
        let missing = build(&draft, Some(&account()), &zone(), now()).unwrap_err();
        assert!(missing.iter().any(|item| item.choice && item.field == "people"));
        let offered = offered(&draft, "0");
        assert_eq!(offered.len(), 3);
        choose(&mut draft, "0", offered[1].clone()).unwrap();
        assert_eq!(draft.people[0].resolved(), Some((2, "Aziz Tursunov")));
        assert_eq!(resolution(Vec::new()), RefState::NotFound);
    }

    #[test]
    fn everyone_in_a_group_waits_for_members_and_resets_with_the_group() {
        let mut drafts = vec![check_in_draft()];
        let mut next = 1;
        apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"draft": "d1", "delivery": "group", "group": "Savdo", "everyone": true,
                "schedule": {"repeat": "daily", "time": "09:00"}})),
            &mut next,
        )
        .unwrap();
        let draft = &mut drafts[0];
        assert!(draft.people.is_empty());
        assert!(draft.has_pending());
        draft.group = Some(resolved("Savdo", -100));
        let missing = build(draft, Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(missing[0].problem, "the group members are still being loaded");
        draft.people = vec![resolved("Aziz", 11), resolved("Vali", 12)];
        draft.everyone_loaded = true;
        assert!(!draft.has_pending());
        let built = build(draft, Some(&account()), &zone(), now()).unwrap();
        let TaskAction::TelegramCheckIn { recipients, .. } = built.action else {
            panic!("check-in")
        };
        assert_eq!(recipients.len(), 2);
        // Another group: the member list is loaded again.
        apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"draft": "d1", "group": "Marketing"})),
            &mut next,
        )
        .unwrap();
        assert!(drafts[0].people.is_empty());
        assert!(!drafts[0].everyone_loaded);
        drafts[0].group = Some(resolved("Marketing", -200));
        drafts[0].everyone_loaded = true;
        let missing = build(&drafts[0], Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(
            missing[0].problem,
            "the group has no members besides the owner, admins and bots"
        );
    }

    #[test]
    fn names_match_by_word_starts() {
        assert!(name_matches("aziz", "Aziz Karimov"));
        assert!(name_matches("Aziz K", "Aziz Karimov"));
        assert!(name_matches("o‘ktam", "O'ktam Aliyev"));
        assert!(!name_matches("ziz", "Aziz Karimov"));
        assert!(!name_matches("", "Aziz"));
    }

    #[test]
    fn group_check_ins_need_a_resolved_group_and_timing_fits() {
        let mut draft = check_in_draft();
        draft.delivery = Some(Delivery::Group);
        draft.schedule = ScheduleDraft {
            repeat: Some(Repeat::Weekly),
            weekday: Some(1),
            time: Some("08:30".into()),
            ..Default::default()
        };
        let missing = build(&draft, Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(missing[0].field, "group");
        draft.group = Some(resolved("Savdo", -100));
        draft.close_after_hours = Some(3);
        let missing = build(&draft, Some(&account()), &zone(), now()).unwrap_err();
        assert_eq!(missing[0].field, "close_after_hours");
        draft.close_after_hours = None;
        let built = build(&draft, Some(&account()), &zone(), now()).unwrap();
        // Next Monday 08:30 local.
        assert_eq!(rfc3339(built.first_run).unwrap(), "2026-12-14T03:30:00Z");
        assert_eq!(messages_per_day(&built), 3);
    }

    #[test]
    fn one_time_tasks_must_be_in_the_future_and_telegram_needs_an_account() {
        let mut draft = Draft::new("d1".into());
        draft.kind = Some(DraftKind::Notification);
        draft.body = "Hisobotni tekshir".into();
        draft.schedule = ScheduleDraft {
            repeat: Some(Repeat::Once),
            date: Some("2026-12-12".into()),
            time: Some("09:00".into()),
            ..Default::default()
        };
        let missing = build(&draft, None, &zone(), now()).unwrap_err();
        assert_eq!(missing[0].field, "schedule.date");
        draft.schedule.date = Some("2026-12-20".into());
        let built = build(&draft, None, &zone(), now()).unwrap();
        assert_eq!(built.name, "Hisobotni tekshir");
        let telegram = check_in_draft();
        assert!(
            build(&telegram, None, &zone(), now())
                .unwrap_err()
                .iter()
                .any(|m| m.field == "account")
        );
    }

    #[test]
    fn patches_are_bounded_and_people_keep_their_resolution() {
        let mut drafts = vec![check_in_draft()];
        let mut next = 1;
        apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"draft": "d1", "people": ["aziz karimov", "Vali"]})),
            &mut next,
        )
        .unwrap();
        assert!(drafts[0].people[0].resolved().is_some());
        assert_eq!(drafts[0].people[1].state, RefState::Pending);
        apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"draft": "d1", "remove_people": ["Vali"]})),
            &mut next,
        )
        .unwrap();
        assert_eq!(drafts[0].people.len(), 1);
        assert!(
            apply_patch(
                &mut drafts,
                &patch(serde_json::json!({"draft": "d9", "goal": "x"})),
                &mut next
            )
            .is_err()
        );
        let long = "x".repeat(MAX_FIELD_CHARS + 1);
        assert!(
            apply_patch(
                &mut drafts,
                &patch(serde_json::json!({"draft": "d1", "goal": long})),
                &mut next
            )
            .is_err()
        );
        let many: Vec<DraftPatch> =
            (0..MAX_DRAFTS).map(|_| patch(serde_json::json!({"kind": "notification"}))).collect();
        for item in &many[1..] {
            apply_patch(&mut drafts, item, &mut next).unwrap();
        }
        assert!(apply_patch(&mut drafts, &many[0], &mut next).is_err());
        apply_patch(
            &mut drafts,
            &patch(serde_json::json!({"draft": "d1", "remove": true})),
            &mut next,
        )
        .unwrap();
        assert_eq!(drafts.len(), MAX_DRAFTS - 1);
    }
}
