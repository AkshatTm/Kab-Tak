use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};

const WORDS: &[(&str, f64)] = &[
    ("one", 1.0),
    ("two", 2.0),
    ("three", 3.0),
    ("four", 4.0),
    ("five", 5.0),
    ("six", 6.0),
    ("seven", 7.0),
    ("eight", 8.0),
    ("nine", 9.0),
    ("ten", 10.0),
    ("eleven", 11.0),
    ("twelve", 12.0),
    ("fifteen", 15.0),
    ("twenty", 20.0),
    ("thirty", 30.0),
    ("forty", 40.0),
    ("fifty", 50.0),
    ("sixty", 60.0),
    ("ninety", 90.0),
    ("a", 1.0),
    ("an", 1.0),
    ("ek", 1.0),
    ("do", 2.0),
    ("teen", 3.0),
    ("char", 4.0),
    ("chaar", 4.0),
    ("paanch", 5.0),
    ("panch", 5.0),
    ("chhe", 6.0),
    ("saat", 7.0),
    ("aath", 8.0),
    ("nau", 9.0),
    ("das", 10.0),
    ("gyarah", 11.0),
    ("barah", 12.0),
    ("pandrah", 15.0),
    ("bees", 20.0),
    ("pachees", 25.0),
    ("pachis", 25.0),
    ("tees", 30.0),
    ("chalis", 40.0),
    ("chaalis", 40.0),
    ("paintalis", 45.0),
    ("pachas", 50.0),
    ("pachpan", 55.0),
    ("pona", 0.75),
    ("paun", 0.75),
    ("पैंतालीस", 45.0),
    ("dedh", 1.5),
    ("derh", 1.5),
    ("dhai", 2.5),
    ("dhaai", 2.5),
    ("adhai", 2.5),
    ("aadha", 0.5),
    ("aadhe", 0.5),
    ("adha", 0.5),
    ("pauna", 0.75),
    ("एक", 1.0),
    ("दो", 2.0),
    ("तीन", 3.0),
    ("चार", 4.0),
    ("पाँच", 5.0),
    ("पांच", 5.0),
    ("दस", 10.0),
    ("पंद्रह", 15.0),
    ("बीस", 20.0),
    ("तीस", 30.0),
    ("डेढ़", 1.5),
    ("ढाई", 2.5),
    ("आधा", 0.5),
    ("आधे", 0.5),
];
const MODIFIERS: &[(&str, f64)] = &[
    ("sava", 0.25),
    ("sawa", 0.25),
    ("सवा", 0.25),
    ("paune", -0.25),
    ("पौने", -0.25),
    ("sadhe", 0.5),
    ("saadhe", 0.5),
    ("saade", 0.5),
    ("sade", 0.5),
    ("साढ़े", 0.5),
];
const WORD: &str = r"[\p{L}\p{N}_]";
const MATERIAL: &str = r"(?:video|lecture|lec|recording|tutorial|वीडियो|लेक्चर)s?";

fn any(table: &[(&str, f64)]) -> String {
    let mut words: Vec<&str> = table.iter().map(|(word, _)| *word).collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    words.join("|")
}

fn regex(pattern: String) -> Regex {
    Regex::new(&format!("(?i){pattern}")).expect("duration pattern")
}

static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    let number = [
        r"three\s+quarters\s+of\s+an?|(?:a\s+)?quarter(?:\s+of)?(?:\s+an?)?|half(?:\s+an?)?",
        r"|(?:a\s+)?couple(?:\s+of)?",
        r"|(?:twenty|thirty|forty|fifty)[\s-](?:one|two|three|four|five|six|seven|eight|nine)",
        r"|[0-9०-९]+(?:\.[0-9०-९]+|,[0-9०-९](?![0-9०-९]))?|(?:",
        &any(WORDS),
        r")(?![a-z])",
    ]
    .concat();
    let hours = r"hours?|hrs?|gha?nt(?:on|ay|aa|a|e|o)|(?:घंट|घण्ट|घन्ट)(?:ों|ा|े)?|(?P<h>h)";
    let minutes = r"minutes?|mins?|minat|minit|मिनि?ट(?:ों)?|(?P<m>m)";
    let modifiers = any(MODIFIERS);
    regex(format!(
        r"(?:(?<![\p{{L}}\p{{N}}_.\x{{0900}}-\x{{097F}}])|(?<=[0-9०-९]h))(?<!hundred )(?<!hundred and )(?:(?:(?P<mod>{modifiers})\s+)?(?P<num>{number})|(?P<alone>{modifiers}))(?P<half>\s+and\s+a\s+half)?\s*-?\s*(?:(?P<hours>{hours})|{minutes})(?![a-z])(?P<tail>\s+and\s+a\s+half)?"
    ))
});
static JOIN: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(?:and|aur|&|,)?\s*$".into()));
static BARE_MINUTES: LazyLock<Regex> = LazyLock::new(|| {
    regex(format!(
        r"^\s*([0-5][0-9०-९])(?=\s*(?:$|[.;!?)]|,(?![0-9०-९])|lag(?:ega|enge|egi)(?!{WORD})))"
    ))
});
static MATERIAL_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    regex(format!(
        r"^\s*(?:(?:long|left|remaining|bacha|bachi|bache)(?!{WORD})|-?\s*(?:(?:of|ka|ki|ke|का|की|के)\s+)?(?:(?!(?:for|on|to|in|at|mein|me|lagega|lagenge)(?!{WORD})){WORD}+\s+){{0,2}}?{MATERIAL}(?![a-z]))"
    ))
});
static MATERIAL_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    regex(format!(
        r"(?<!{WORD}){MATERIAL}(?:'s)?\s*(?:(?:(?:is|of|hai|length)(?!{WORD})|[:(])\s*)?(?:(?:about|around)\s+)?$"
    ))
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duration {
    pub minutes: i64,
    pub start: usize,
    pub end: usize,
    pub material: bool,
}

struct Found {
    minutes: f64,
    start: usize,
    end: usize,
    hours: bool,
}

fn lookup(table: &[(&str, f64)], word: &str) -> f64 {
    table
        .iter()
        .find(|(known, _)| *known == word)
        .map_or(0.0, |(_, value)| *value)
}

fn value(found: &Captures<str>) -> f64 {
    let group = |name| found.name(name).map_or("", |m| m.as_str()).to_lowercase();
    let number = ascii_digits(&group("num"))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let modifier = found
        .name("mod")
        .map_or_else(|| group("alone"), |_| group("mod"));
    let mut value = if number.is_empty() {
        1.0
    } else if number.starts_with(|c: char| c.is_ascii_digit()) {
        number.replace(',', ".").parse().unwrap_or(0.0)
    } else if number.starts_with("three quarters") {
        0.75
    } else if number.contains("quarter") {
        0.25
    } else if number.starts_with("half") {
        0.5
    } else if number.contains("couple") {
        2.0
    } else {
        number
            .split([' ', '-'])
            .map(|word| lookup(WORDS, word))
            .sum()
    };
    if found.name("half").is_some() || found.name("tail").is_some() {
        value += 0.5;
    }
    value + lookup(MODIFIERS, &modifier)
}

fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '०'..='९' => char::from(b'0' + (u32::from(c) - u32::from('०')) as u8),
            _ => c,
        })
        .collect()
}

pub fn find_durations(text: &str) -> Vec<Duration> {
    let mut found: Vec<Found> = Vec::new();
    for m in DURATION.captures_iter(text).map_while(Result::ok) {
        let Some(whole) = m.get(0) else { continue };
        let after_digit = m
            .name("num")
            .is_some_and(|n| ascii_digits(n.as_str()).ends_with(|c: char| c.is_ascii_digit()));
        if (m.name("h").is_some() || m.name("m").is_some()) && !after_digit {
            continue;
        }
        let hours = m.name("hours").is_some();
        let mut minutes = value(&m) * if hours { 60.0 } else { 1.0 };
        let mut end = whole.end();
        if hours
            && let Ok(Some(bare)) = BARE_MINUTES.captures(&text[end..])
            && let (Some(all), Some(digits)) = (bare.get(0), bare.get(1))
        {
            minutes += ascii_digits(digits.as_str()).parse().unwrap_or(0.0);
            end += all.end();
        }
        if let Some(prev) = found.last_mut()
            && prev.hours
            && !hours
            && minutes < 60.0
            && text
                .get(prev.end..whole.start())
                .is_some_and(|gap| JOIN.is_match(gap).unwrap_or(false))
        {
            prev.minutes += minutes;
            prev.end = end;
            prev.hours = false;
            continue;
        }
        found.push(Found {
            minutes,
            start: whole.start(),
            end,
            hours,
        });
    }
    let chars = |byte: usize| text[..byte].chars().count();
    found
        .iter()
        .map(|d| Duration {
            minutes: d.minutes.round_ties_even() as i64,
            start: chars(d.start),
            end: chars(d.end),
            material: MATERIAL_AFTER.is_match(&text[d.end..]).unwrap_or(false)
                || MATERIAL_BEFORE.is_match(&text[..d.start]).unwrap_or(false),
        })
        .collect()
}

pub fn stated_estimate(estimate: Option<i64>, text: &str, video_quantities: &[f64]) -> Option<i64> {
    let wanted = estimate?;
    let same: Vec<Duration> = find_durations(text)
        .into_iter()
        .filter(|d| d.minutes == wanted)
        .collect();
    let only_the_video = video_quantities.contains(&(wanted as f64)) && same.len() < 2;
    (same.iter().any(|d| !d.material) && !only_the_video).then_some(wanted)
}

const FILLER: &str = r"(?:~|≈|(?<![\p{L}\p{N}_])(?:approx\.(?=[\p{L}\p{N}_])|(?:about|approx|around|for|in)(?![\p{L}\p{N}_])))";

static EMPTY_BRACKETS: LazyLock<Regex> =
    LazyLock::new(|| regex(format!(r"[(\[]\s*(?:{FILLER}\s*)*[)\]]")));
static DANGLING: LazyLock<Regex> =
    LazyLock::new(|| regex(format!(r"(?:[\s\-–—:,;|]*{FILLER})+\s*$")));

fn removed(pattern: &Regex, text: String) -> String {
    match pattern.try_replacen(&text, 0, "") {
        Ok(out) => out.into_owned(),
        Err(_) => text,
    }
}

pub fn strip_unsaid(title: &str, text: &str) -> String {
    let said: Vec<i64> = find_durations(text).iter().map(|d| d.minutes).collect();
    let mut unsaid = find_durations(title);
    unsaid.retain(|d| !said.contains(&d.minutes));
    if unsaid.is_empty() {
        return title.to_owned();
    }
    let byte = |text: &str, at: usize| {
        text.char_indices()
            .nth(at)
            .map_or(text.len(), |(index, _)| index)
    };
    let mut kept = title.to_owned();
    for d in unsaid.iter().rev() {
        kept.replace_range(byte(&kept, d.start)..byte(&kept, d.end), "");
    }
    let kept = removed(&DANGLING, removed(&EMPTY_BRACKETS, kept));
    kept.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c| " -–—:,;|~≈".contains(c))
        .to_owned()
}
