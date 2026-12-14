//! Deterministic Uzbek/Russian/English time phrases (ADR-0039 amendment 1,
//! C4). Works without AI: "ertaga 9 da", "kechki 7", "har dushanba 10:00",
//! "2 soatdan keyin", "через час", "every day at 18:30", "oy oxirida".
//! Anything ambiguous is returned as a question, never guessed.

use time::{Date, Duration, Month, PrimitiveDateTime, Time};

use super::draft::{Repeat, ScheduleDraft};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum When {
    /// The schedule; fields the text does not give stay empty.
    Found(ScheduleDraft),
    /// Understood in part; the owner must choose (e.g. 7 → 07:00 or 19:00).
    Ask { partial: ScheduleDraft, question: &'static str },
    /// A repeat the scheduler does not have (every working day).
    Unsupported(&'static str),
}

const WEEKDAYS: &[(&[&str], u8)] = &[
    (&["dushanba", "понедельник", "понедельникам", "monday", "mondays"], 1),
    (&["seshanba", "вторник", "вторникам", "tuesday", "tuesdays"], 2),
    (&["chorshanba", "среда", "среду", "средам", "wednesday", "wednesdays"], 3),
    (&["payshanba", "четверг", "четвергам", "thursday", "thursdays"], 4),
    (&["juma", "пятница", "пятницу", "пятницам", "friday", "fridays"], 5),
    (&["shanba", "суббота", "субботу", "субботам", "saturday", "saturdays"], 6),
    (&["yakshanba", "воскресенье", "воскресеньям", "sunday", "sundays"], 7),
];

/// Uzbek case endings that may follow a day word: "jumada", "dushanbaga".
const UZ_ENDINGS: &[&str] = &["", "da", "ga", "dan", "kuni", "si", "ni", "lari"];

const EVERY: &[&str] = &["har", "каждый", "каждую", "каждое", "каждые", "every", "по"];
const MORNING: &[&str] = &["ertalab", "ertalabki", "tongda", "утра", "утром", "morning", "am"];
const EVENING: &[&str] = &[
    "kechki",
    "kechqurun",
    "kechqurungi",
    "kunduzi",
    "tushdan",
    "вечера",
    "вечером",
    "дня",
    "днём",
    "днем",
    "evening",
    "afternoon",
    "tonight",
    "pm",
];
const NIGHT: &[&str] = &["kechasi", "tunda", "ночи", "ночью", "night"];

fn tokens(text: &str) -> Vec<String> {
    let folded = text.to_lowercase().replace(['’', 'ʻ', 'ʼ', '`', '‘'], "'");
    folded
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '!' | '?' | '(' | ')' | '"'))
        .map(|token| token.trim_matches(|c: char| c == '.' || c == '-' || c == '\''))
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_any(token: &str, words: &[&str]) -> bool {
    words.contains(&token)
}

fn stem_is(token: &str, word: &str) -> bool {
    token.strip_prefix(word).is_some_and(|rest| UZ_ENDINGS.contains(&rest.trim_start_matches('-')))
}

fn weekday_of(token: &str) -> Option<u8> {
    WEEKDAYS
        .iter()
        .find(|(words, _)| words.iter().any(|word| stem_is(token, word)))
        .map(|(_, day)| *day)
}

/// A number token, also with an Uzbek ending: "9", "9da", "9-da", "2ta".
fn number(token: &str) -> Option<u32> {
    let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
    let rest = token[digits.len()..].trim_start_matches('-');
    if digits.is_empty() || digits.len() > 3 || !matches!(rest, "" | "da" | "ga" | "ta" | "ni") {
        return None;
    }
    digits.parse().ok()
}

/// "9:30", "09:30da" (a dot is a date: "20.12").
fn clock(token: &str) -> Option<(u32, u32)> {
    let token = token.trim_end_matches("da").trim_end_matches('-');
    let (hour, minute) = token.split_once(':')?;
    if hour.is_empty() || hour.len() > 2 || minute.len() != 2 {
        return None;
    }
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// "2026-12-20" or "20.12" / "20.12.2026".
fn date_token(token: &str, today: Date) -> Option<Date> {
    if let [year, month, day] = token.split('-').collect::<Vec<_>>().as_slice()
        && year.len() == 4
    {
        let month = Month::try_from(month.parse::<u8>().ok()?).ok()?;
        return Date::from_calendar_date(year.parse().ok()?, month, day.parse().ok()?).ok();
    }
    let parts: Vec<&str> = token.split('.').collect();
    let (day, month, year) = match parts.as_slice() {
        [day, month] if day.len() <= 2 && month.len() == 2 => (day, month, today.year()),
        [day, month, year] if year.len() == 4 => (day, month, year.parse().ok()?),
        _ => return None,
    };
    let month = Month::try_from(month.parse::<u8>().ok()?).ok()?;
    let date = Date::from_calendar_date(year, month, day.parse().ok()?).ok()?;
    // "20.12" without a year means the next such day.
    if parts.len() == 2 && date < today {
        return Date::from_calendar_date(year + 1, month, date.day()).ok();
    }
    Some(date)
}

fn ymd(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), u8::from(date.month()), date.day())
}

fn hm(hour: u32, minute: u32) -> String {
    format!("{hour:02}:{minute:02}")
}

fn last_day_of_month(date: Date) -> Date {
    let mut day = date;
    while let Some(next) = day.next_day().filter(|next| next.month() == date.month()) {
        day = next;
    }
    day
}

fn next_weekday(today: Date, weekday: u8, time: Option<(u32, u32)>, now: Time) -> Date {
    let current = today.weekday().number_from_monday();
    let mut ahead = (i64::from(weekday) - i64::from(current)).rem_euclid(7);
    let later_today = time.is_some_and(|(hour, minute)| {
        Time::from_hms(hour as u8, minute as u8, 0).is_ok_and(|at| at > now)
    });
    if ahead == 0 && !later_today {
        ahead = 7;
    }
    today + Duration::days(ahead)
}

/// A duration: "2 soatdan keyin", "через 30 минут", "in an hour". Returns
/// the minutes and the token range it used.
fn relative(words: &[String]) -> Option<(i64, usize, usize)> {
    let unit = |token: &str| -> Option<i64> {
        if token.starts_with("soat") || token.starts_with("час") || token.starts_with("hour") {
            Some(60)
        } else if token.starts_with("daqiqa")
            || token.starts_with("minut")
            || token.starts_with("минут")
        {
            Some(1)
        } else {
            None
        }
    };
    for (index, word) in words.iter().enumerate() {
        // Uzbek: "<n> soatdan keyin" / "<n> daqiqadan so'ng".
        if let (Some(count), Some(next), Some(after)) =
            (number(word), words.get(index + 1), words.get(index + 2))
            && let Some(minutes) = unit(next)
            && next.ends_with("dan")
            && matches!(after.as_str(), "keyin" | "so'ng")
        {
            return Some((i64::from(count) * minutes, index, index + 3));
        }
        // Russian/English: "через <n> часов", "через час", "in 2 hours", "in an hour".
        if matches!(word.as_str(), "через" | "in") {
            let next = words.get(index + 1)?;
            if let Some(minutes) = unit(next) {
                return Some((minutes, index, index + 2));
            }
            if matches!(next.as_str(), "an" | "a")
                && let Some(minutes) = words.get(index + 2).and_then(|token| unit(token))
            {
                return Some((minutes, index, index + 3));
            }
            if let (Some(count), Some(minutes)) =
                (number(next), words.get(index + 2).and_then(|token| unit(token)))
            {
                return Some((i64::from(count) * minutes, index, index + 3));
            }
        }
    }
    None
}

/// "har 2 soatda", "каждые 3 часа", "every 4 hours", "har soatda", "hourly".
fn hourly(words: &[String]) -> Option<(u32, usize, usize)> {
    let hour_word = |token: &str| {
        token.starts_with("soat") || token.starts_with("час") || token.starts_with("hour")
    };
    for (index, word) in words.iter().enumerate() {
        if word == "hourly" || word == "ежечасно" {
            return Some((1, index, index + 1));
        }
        if !is_any(word, EVERY) {
            continue;
        }
        let next = words.get(index + 1)?;
        if hour_word(next) {
            return Some((1, index, index + 2));
        }
        if let (Some(count), Some(unit)) = (number(next), words.get(index + 2))
            && hour_word(unit)
        {
            return Some((count, index, index + 3));
        }
    }
    None
}

#[derive(Default)]
struct Clock {
    exact: Option<(u32, u32)>,
    bare_hour: Option<u32>,
}

fn time_of_day(words: &[String]) -> Clock {
    let mut found = Clock::default();
    for (index, word) in words.iter().enumerate() {
        if let Some(at) = clock(word) {
            found.exact = Some(at);
            return found;
        }
        if matches!(word.as_str(), "tushda" | "полдень" | "noon") {
            found.exact = Some((12, 0));
            return found;
        }
        // "12pm", "7am".
        if let Some(digits) = word.strip_suffix("pm").or_else(|| word.strip_suffix("am"))
            && let Ok(hour) = digits.parse::<u32>()
            && (1..=12).contains(&hour)
        {
            let hour = match (word.ends_with("pm"), hour) {
                (true, 12) => 12,
                (true, hour) => hour + 12,
                (false, 12) => 0,
                (false, hour) => hour,
            };
            found.exact = Some((hour, 0));
            return found;
        }
        let Some(hour) = number(word).filter(|hour| *hour <= 24) else { continue };
        let next = words.get(index + 1).map(String::as_str).unwrap_or_default();
        let before = index.checked_sub(1).and_then(|at| words.get(at)).map(String::as_str);
        let marked = word.ends_with("da")
            || matches!(next, "da" | "ga" | "am" | "pm" | "часов" | "часа" | "час" | "o'clock")
            || matches!(before, Some("soat" | "в" | "at" | "к"))
            || MORNING.contains(&next)
            || EVENING.contains(&next)
            || NIGHT.contains(&next)
            || before.is_some_and(|word| {
                MORNING.contains(&word) || EVENING.contains(&word) || NIGHT.contains(&word)
            });
        if marked {
            found.bare_hour = Some(hour % 24);
            return found;
        }
    }
    found
}

/// Reads a schedule from `text`, with `now` in the owner's local time.
/// None when the text names no time at all.
pub(crate) fn parse_when(text: &str, now: PrimitiveDateTime) -> Option<When> {
    let mut words = tokens(text);
    let today = now.date();
    let has = |words: &[String], options: &[&str]| words.iter().any(|word| is_any(word, options));

    // Every working day: the scheduler has no such repeat.
    let workday = words.windows(2).any(|pair| pair[0] == "ish" && pair[1].starts_with("kun"))
        || has(
            &words,
            &["будням", "будние", "будний", "weekday", "weekdays", "workday", "workdays"],
        );
    if workday && has(&words, &["har", "по", "every", "каждый", "weekdays", "workdays"]) {
        return Some(When::Unsupported("every working day"));
    }

    if let Some((every, from, to)) = hourly(&words) {
        words.drain(from..to);
        let clock = time_of_day(&words);
        let mut schedule = ScheduleDraft {
            repeat: Some(Repeat::Hourly),
            every_hours: Some(i64::from(every)),
            ..ScheduleDraft::default()
        };
        if let Some((hour, minute)) = clock.exact {
            schedule.time = Some(hm(hour, minute));
        }
        return Some(When::Found(schedule));
    }

    if let Some((minutes, _, _)) = relative(&words) {
        let at = now + Duration::minutes(minutes);
        return Some(When::Found(ScheduleDraft {
            repeat: Some(Repeat::Once),
            date: Some(ymd(at.date())),
            time: Some(hm(u32::from(at.hour()), u32::from(at.minute()))),
            ..ScheduleDraft::default()
        }));
    }

    let every = has(&words, EVERY);
    let daily = has(&words, &["ежедневно", "daily", "everyday"])
        || words.windows(2).any(|pair| {
            is_any(&pair[0], EVERY)
                && (pair[1].starts_with("kun") || matches!(pair[1].as_str(), "день" | "day"))
        });
    let weekday = words.iter().find_map(|word| weekday_of(word));
    let day_after = has(&words, &["indinga", "indin", "послезавтра"])
        || words.windows(3).any(|w| w[0] == "day" && w[1] == "after" && w[2] == "tomorrow");
    let day_offset = if day_after {
        Some(2)
    } else if has(&words, &["ertaga", "ertangi", "завтра", "tomorrow"]) {
        Some(1)
    } else if has(&words, &["bugun", "сегодня", "today", "tonight"]) {
        Some(0)
    } else {
        None
    };
    let month_end = words.windows(2).any(|pair| pair[0] == "oy" && pair[1].starts_with("oxir"))
        || words.windows(2).any(|pair| pair[0] == "конце" && pair[1] == "месяца")
        || words.windows(2).any(|pair| pair[0] == "end" && pair[1] == "of")
            && has(&words, &["month"]);
    let explicit_date = words.iter().find_map(|word| date_token(word, today));

    let clock = time_of_day(&words);
    let evening = has(&words, EVENING);
    let morning = has(&words, MORNING);
    let night = has(&words, NIGHT);
    let mut ask = None;
    let time = match (clock.exact, clock.bare_hour) {
        (Some(at), _) => Some(at),
        (None, Some(hour)) => {
            let hour = if evening && (1..12).contains(&hour) {
                Some(hour + 12)
            } else if night && (1..=5).contains(&hour) || morning && hour < 12 {
                Some(hour)
            } else if night && (6..12).contains(&hour) {
                Some(hour + 12)
            } else if hour == 0 || hour >= 12 || (8..=11).contains(&hour) {
                // 8-11 without a word means morning; 12 is noon.
                Some(hour)
            } else {
                ask = Some("Is it morning or evening (for example 07:00 or 19:00)?");
                None
            };
            hour.map(|hour| (hour, 0))
        }
        (None, None) => None,
    };

    let nothing = time.is_none()
        && ask.is_none()
        && !daily
        && weekday.is_none()
        && day_offset.is_none()
        && !month_end
        && explicit_date.is_none();
    if nothing {
        return None;
    }

    let mut schedule =
        ScheduleDraft { time: time.map(|(h, m)| hm(h, m)), ..ScheduleDraft::default() };
    if daily {
        schedule.repeat = Some(Repeat::Daily);
    } else if let (true, Some(day)) = (every, weekday) {
        schedule.repeat = Some(Repeat::Weekly);
        schedule.weekday = Some(i64::from(day));
    } else {
        let date = if let Some(date) = explicit_date {
            Some(date)
        } else if month_end {
            Some(last_day_of_month(today))
        } else if let Some(offset) = day_offset {
            Some(today + Duration::days(offset))
        } else if let Some(day) = weekday {
            Some(next_weekday(today, day, time, now.time()))
        } else if let Some((hour, minute)) = time {
            // Only a time: the next such moment.
            let at = Time::from_hms(hour as u8, minute as u8, 0).ok()?;
            Some(if at > now.time() { today } else { today + Duration::days(1) })
        } else {
            None
        };
        schedule.repeat = Some(Repeat::Once);
        schedule.date = date.map(ymd);
    }
    Some(match ask {
        Some(question) => When::Ask { partial: schedule, question },
        None => When::Found(schedule),
    })
}

/// The parser's reading as a fact for the AI prompt.
pub(crate) fn hint(when: &When) -> serde_json::Value {
    match when {
        When::Found(schedule) => serde_json::json!({ "schedule": schedule }),
        When::Ask { partial, question } => {
            serde_json::json!({ "schedule": partial, "ask_the_owner": question })
        }
        When::Unsupported(what) => serde_json::json!({ "unsupported": what }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sunday 2026-12-13 15:20 local.
    fn now() -> PrimitiveDateTime {
        PrimitiveDateTime::new(
            Date::from_calendar_date(2026, Month::December, 13).unwrap(),
            Time::from_hms(15, 20, 0).unwrap(),
        )
    }

    fn found(text: &str) -> ScheduleDraft {
        match parse_when(text, now()) {
            Some(When::Found(schedule)) => schedule,
            other => panic!("{text}: {other:?}"),
        }
    }

    fn once(date: &str, time: &str) -> ScheduleDraft {
        ScheduleDraft {
            repeat: Some(Repeat::Once),
            date: Some(date.to_owned()),
            time: Some(time.to_owned()),
            ..ScheduleDraft::default()
        }
    }

    #[test]
    fn one_time_phrases() {
        for (text, date, time) in [
            ("ertaga 9 da eslat", "2026-12-14", "09:00"),
            ("Ertaga soat 10:30da", "2026-12-14", "10:30"),
            ("indinga kechki 7 da", "2026-12-15", "19:00"),
            ("bugun kechqurun 8da", "2026-12-13", "20:00"),
            ("завтра в 9 утра", "2026-12-14", "09:00"),
            ("послезавтра в 18:00", "2026-12-15", "18:00"),
            ("tomorrow at 7pm", "2026-12-14", "19:00"),
            ("the day after tomorrow at 10", "2026-12-15", "10:00"),
            ("jumada 17:00 da", "2026-12-18", "17:00"),
            ("dushanba kuni ertalab 9 da", "2026-12-14", "09:00"),
            ("в пятницу в 17:00", "2026-12-18", "17:00"),
            ("2 soatdan keyin", "2026-12-13", "17:20"),
            ("30 daqiqadan keyin", "2026-12-13", "15:50"),
            ("через час", "2026-12-13", "16:20"),
            ("через 3 часа", "2026-12-13", "18:20"),
            ("in 45 minutes", "2026-12-13", "16:05"),
            ("oy oxirida 18:00 da", "2026-12-31", "18:00"),
            ("в конце месяца в 10:00", "2026-12-31", "10:00"),
            ("25.12 kuni 9:00", "2026-12-25", "09:00"),
            ("2027-01-05 14:00", "2027-01-05", "14:00"),
            ("tushda", "2026-12-14", "12:00"),
            ("21:00 da", "2026-12-13", "21:00"),
            ("9:00 da", "2026-12-14", "09:00"),
        ] {
            assert_eq!(found(text), once(date, time), "{text}");
        }
    }

    #[test]
    fn repeating_phrases() {
        let daily = |time: &str| ScheduleDraft {
            repeat: Some(Repeat::Daily),
            time: Some(time.to_owned()),
            ..ScheduleDraft::default()
        };
        assert_eq!(found("har kuni 9 da"), daily("09:00"));
        assert_eq!(found("har kuni kechki 6 da"), daily("18:00"));
        assert_eq!(found("каждый день в 18:30"), daily("18:30"));
        assert_eq!(found("every day at 8"), daily("08:00"));
        let weekly = found("har dushanba 10:00 da");
        assert_eq!((weekly.repeat, weekly.weekday), (Some(Repeat::Weekly), Some(1)));
        let weekly = found("по пятницам в 17:00");
        assert_eq!((weekly.repeat, weekly.weekday), (Some(Repeat::Weekly), Some(5)));
        let hourly = found("har 2 soatda");
        assert_eq!((hourly.repeat, hourly.every_hours), (Some(Repeat::Hourly), Some(2)));
        assert_eq!(found("каждые 3 часа").every_hours, Some(3));
        assert_eq!(found("every hour").every_hours, Some(1));
    }

    #[test]
    fn unclear_phrases_ask_or_are_refused() {
        match parse_when("ertaga 7 da", now()) {
            Some(When::Ask { partial, .. }) => {
                assert_eq!(partial.date.as_deref(), Some("2026-12-14"));
                assert_eq!(partial.time, None);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            parse_when("har ish kuni 9 da", now()),
            Some(When::Unsupported("every working day"))
        );
        assert_eq!(
            parse_when("по будням в 9", now()),
            Some(When::Unsupported("every working day"))
        );
        // A day without a time leaves the time empty for the form to ask.
        let partial = found("ertaga hisobot yubor");
        assert_eq!((partial.date.as_deref(), partial.time), (Some("2026-12-14"), None));
        assert_eq!(parse_when("Aziz bilan gaplash", now()), None);
        assert_eq!(parse_when("3 ta odamga yoz", now()), None);
    }
}
