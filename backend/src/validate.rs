use chrono::{NaiveDate, NaiveTime};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::time::{At, parse_at, timestamp_at};
use crate::{Error, Result};

const MARK: char = '\u{ffff}';
const NOT_FINITE: &str = "\"\\uffffinf\"";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldError {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub loc: Vec<Value>,
    pub msg: String,
}

#[derive(Default)]
pub struct Cx {
    loc: Vec<Value>,
    errors: Vec<FieldError>,
    null_is_default: bool,
    json_mode: bool,
}

pub trait Validate: Sized {
    const NAME: &'static str;
    const NULL_IS_DEFAULT: bool = false;
    fn validate(cx: &mut Cx, value: &Value) -> Option<Self>;
}

fn plural(count: usize, noun: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{s}")
}

fn without_underscores(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split('_').collect();
    let joined_digits = parts.windows(2).all(|pair| {
        pair[0].ends_with(|c: char| c.is_ascii_digit())
            && pair[1].starts_with(|c: char| c.is_ascii_digit())
    });
    joined_digits.then(|| parts.concat())
}

fn parse_int(text: &str) -> Option<i128> {
    let text = without_underscores(text.trim())?;
    let whole = match text.split_once('.') {
        Some((whole, zeros)) if zeros.bytes().all(|b| b == b'0') => whole,
        Some(_) => return None,
        None => text.as_str(),
    };
    whole.parse().ok()
}

impl Cx {
    pub fn fail<T>(&mut self, kind: &'static str, msg: impl Into<String>) -> Option<T> {
        self.errors.push(FieldError {
            kind,
            loc: self.loc.clone(),
            msg: msg.into(),
        });
        None
    }

    fn at<T>(&mut self, segment: Value, rule: impl FnOnce(&mut Cx) -> T) -> T {
        self.loc.push(segment);
        let out = rule(self);
        self.loc.pop();
        out
    }

    fn get<'v>(&self, map: &'v Map<String, Value>, key: &str) -> Option<&'v Value> {
        map.get(key)
            .filter(|value| !(self.null_is_default && value.is_null()))
    }

    pub fn object<'v>(&mut self, value: &'v Value) -> Option<&'v Map<String, Value>> {
        match value.as_object() {
            Some(map) => Some(map),
            None if self.json_mode => self.fail("model_type", "Input should be an object"),
            None => self.fail(
                "model_attributes_type",
                "Input should be a valid dictionary or object to extract fields from",
            ),
        }
    }

    pub fn dict(&mut self, value: &Value) -> Option<Map<String, Value>> {
        match value.as_object() {
            Some(map) => Some(map.clone()),
            None => self.fail("dict_type", "Input should be a valid dictionary"),
        }
    }

    pub fn required<T>(
        &mut self,
        map: &Map<String, Value>,
        key: &str,
        rule: impl FnOnce(&mut Cx, &Value) -> Option<T>,
    ) -> Option<T> {
        let found = self.get(map, key);
        self.at(key.into(), |cx| match found {
            Some(value) => rule(cx, value),
            None => cx.fail("missing", "Field required"),
        })
    }

    pub fn optional<T>(
        &mut self,
        map: &Map<String, Value>,
        key: &str,
        rule: impl FnOnce(&mut Cx, &Value) -> Option<T>,
    ) -> Option<Option<T>> {
        match self.get(map, key) {
            None | Some(Value::Null) => Some(None),
            Some(value) => self.at(key.into(), |cx| rule(cx, value)).map(Some),
        }
    }

    pub fn or_default<T>(
        &mut self,
        map: &Map<String, Value>,
        key: &str,
        default: T,
        rule: impl FnOnce(&mut Cx, &Value) -> Option<T>,
    ) -> Option<T> {
        match self.get(map, key) {
            None => Some(default),
            Some(value) => self.at(key.into(), |cx| rule(cx, value)),
        }
    }

    pub fn patch<T>(
        &mut self,
        map: &Map<String, Value>,
        key: &str,
        rule: impl FnOnce(&mut Cx, &Value) -> Option<T>,
    ) -> Option<Option<Option<T>>> {
        match self.get(map, key) {
            None => Some(None),
            Some(Value::Null) => Some(Some(None)),
            Some(value) => self
                .at(key.into(), |cx| rule(cx, value))
                .map(|found| Some(Some(found))),
        }
    }

    fn raw_string<'v>(&mut self, value: &'v Value) -> Option<&'v str> {
        match value.as_str() {
            Some(text) => Some(text),
            None => self.fail("string_type", "Input should be a valid string"),
        }
    }

    fn constrained<'v>(&mut self, value: &'v Value) -> Option<&'v str> {
        let text = self.raw_string(value)?;
        if text.contains(MARK) {
            return self.fail(
                "string_unicode",
                "Input should be a valid string, unable to parse raw data as a unicode string",
            );
        }
        Some(text)
    }

    pub fn string(&mut self, value: &Value) -> Option<String> {
        let text = self.raw_string(value)?;
        if text.contains(MARK) {
            return self.fail(
                "value_error",
                "Value error, text contains an unpaired surrogate",
            );
        }
        Some(text.to_owned())
    }

    pub fn text_in(
        &mut self,
        value: &Value,
        min: usize,
        max: usize,
        strip: bool,
    ) -> Option<String> {
        let mut text = self.constrained(value)?.to_owned();
        if strip {
            text = text.trim().to_owned();
        }
        let length = text.chars().count();
        if length < min {
            let msg = format!("String should have at least {}", plural(min, "character"));
            self.fail("string_too_short", msg)
        } else if length > max {
            let msg = format!("String should have at most {}", plural(max, "character"));
            self.fail("string_too_long", msg)
        } else {
            Some(text)
        }
    }

    pub fn optional_text_in(&mut self, value: &Value, min: usize, max: usize) -> Option<String> {
        let text = self.constrained(value)?.to_owned();
        let length = text.chars().count();
        let (kind, bound, limit) = if length < min {
            ("too_short", "least", min)
        } else if length > max {
            ("too_long", "most", max)
        } else {
            return Some(text);
        };
        let items = plural(limit, "item");
        let msg = format!("Value should have at {bound} {items} after validation, not {length}");
        self.fail(kind, msg)
    }

    pub fn literal(&mut self, value: &Value, options: &[&str]) -> Option<String> {
        if let Some(text) = value.as_str()
            && options.contains(&text)
        {
            return Some(text.to_owned());
        }
        let quoted: Vec<String> = options.iter().map(|o| format!("'{o}'")).collect();
        let listed = match quoted.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => quoted.concat(),
        };
        self.fail("literal_error", format!("Input should be {listed}"))
    }

    fn not_finite<T>(&mut self) -> Option<T> {
        self.fail("finite_number", "Input should be a finite number")
    }

    fn whole(&mut self, value: &Value) -> Option<i128> {
        let unparsed = "Input should be a valid integer, unable to parse string as an integer";
        match value {
            Value::Bool(flag) => Some((*flag).into()),
            Value::Number(number) => {
                if let Some(whole) = number.as_i64() {
                    return Some(whole.into());
                }
                if let Some(whole) = number.as_u64() {
                    return Some(whole.into());
                }
                match number.as_f64() {
                    Some(float) if float.fract() == 0.0 => Some(float as i128),
                    _ => self.fail(
                        "int_from_float",
                        "Input should be a valid integer, got a number with a fractional part",
                    ),
                }
            }
            Value::String(text) if text.starts_with(MARK) => self.not_finite(),
            Value::String(text) => match parse_int(text) {
                Some(whole) => Some(whole),
                None => self.fail("int_parsing", unparsed),
            },
            _ => self.fail("int_type", "Input should be a valid integer"),
        }
    }

    pub fn int(&mut self, value: &Value) -> Option<i64> {
        let whole = self.whole(value)?;
        Some(whole.clamp(i64::MIN.into(), i64::MAX.into()) as i64)
    }

    pub fn int_in(&mut self, value: &Value, min: i64, max: i64) -> Option<i64> {
        let number = self.int(value)?;
        if number < min {
            let msg = format!("Input should be greater than {}", min - 1);
            self.fail("greater_than", msg)
        } else if number > max {
            let msg = format!("Input should be less than or equal to {max}");
            self.fail("less_than_equal", msg)
        } else {
            Some(number)
        }
    }

    pub fn float(&mut self, value: &Value) -> Option<f64> {
        match value {
            Value::Bool(flag) => Some(u8::from(*flag).into()),
            Value::Number(number) => number.as_f64(),
            Value::String(text) if text.starts_with(MARK) => Some(f64::INFINITY),
            Value::String(text) => {
                match without_underscores(text.trim()).and_then(|t| t.parse().ok()) {
                    Some(float) => Some(float),
                    None => self.fail(
                        "float_parsing",
                        "Input should be a valid number, unable to parse string as a number",
                    ),
                }
            }
            _ => self.fail("float_type", "Input should be a valid number"),
        }
    }

    pub fn quantity(&mut self, value: &Value, zero_allowed: bool, max: f64) -> Option<f64> {
        let number = self.float(value)?;
        if !number.is_finite() {
            self.not_finite()
        } else if zero_allowed && number < 0.0 {
            self.fail(
                "greater_than_equal",
                "Input should be greater than or equal to 0",
            )
        } else if !zero_allowed && number <= 0.0 {
            self.fail("greater_than", "Input should be greater than 0")
        } else if number > max {
            let msg = format!("Input should be less than or equal to {max}");
            self.fail("less_than_equal", msg)
        } else {
            Some(number)
        }
    }

    pub fn boolean(&mut self, value: &Value) -> Option<bool> {
        let parsed = match value {
            Value::Bool(flag) => return Some(*flag),
            Value::Number(number) => match number.as_f64() {
                Some(0.0) => Some(false),
                Some(1.0) => Some(true),
                Some(n) if n.fract() == 0.0 => None,
                _ => return self.fail("bool_type", "Input should be a valid boolean"),
            },
            Value::String(text) => match text.to_ascii_lowercase().as_str() {
                "1" | "on" | "t" | "true" | "y" | "yes" => Some(true),
                "0" | "off" | "f" | "false" | "n" | "no" => Some(false),
                _ => None,
            },
            _ => return self.fail("bool_type", "Input should be a valid boolean"),
        };
        match parsed {
            Some(flag) => Some(flag),
            None => self.fail(
                "bool_parsing",
                "Input should be a valid boolean, unable to interpret input",
            ),
        }
    }

    pub fn datetime(&mut self, value: &Value) -> Option<At> {
        let parsed = match value {
            Value::String(text) => parse_at(text),
            Value::Number(number) => timestamp_at(number.as_f64().unwrap_or(f64::NAN)),
            _ => return self.fail("datetime_type", "Input should be a valid datetime"),
        };
        match parsed {
            Ok(at) => Some(at),
            Err(why) => {
                let msg = format!("Input should be a valid datetime or date, {why}");
                self.fail("datetime_from_date_parsing", msg)
            }
        }
    }

    pub fn list<T>(
        &mut self,
        value: &Value,
        item: impl FnMut(&mut Cx, &Value) -> Option<T>,
    ) -> Option<Vec<T>> {
        self.list_in(value, 0, usize::MAX, item)
    }

    pub fn list_in<T>(
        &mut self,
        value: &Value,
        min: usize,
        max: usize,
        mut item: impl FnMut(&mut Cx, &Value) -> Option<T>,
    ) -> Option<Vec<T>> {
        let Some(items) = value.as_array() else {
            return self.fail("list_type", "Input should be a valid list");
        };
        let length = items.len();
        if length < min || length > max {
            let (kind, bound, limit) = if length < min {
                ("too_short", "least", min)
            } else {
                ("too_long", "most", max)
            };
            let limit = plural(limit, "item");
            let msg = format!("List should have at {bound} {limit} after validation, not {length}");
            return self.fail(kind, msg);
        }
        let found: Vec<Option<T>> = items
            .iter()
            .enumerate()
            .map(|(i, value)| self.at(i.into(), |cx| item(cx, value)))
            .collect();
        found.into_iter().collect()
    }
}

fn run<T: Validate>(
    value: &Value,
    prefix: &[&str],
    json_mode: bool,
) -> std::result::Result<T, Vec<FieldError>> {
    let mut cx = Cx {
        loc: prefix.iter().map(|&p| p.into()).collect(),
        errors: Vec::new(),
        null_is_default: T::NULL_IS_DEFAULT,
        json_mode,
    };
    match T::validate(&mut cx, value) {
        Some(out) if cx.errors.is_empty() => Ok(out),
        _ => Err(cx.errors),
    }
}

pub fn parse_value<T: Validate>(
    value: &Value,
    prefix: &[&str],
) -> std::result::Result<T, Vec<FieldError>> {
    run(value, prefix, false)
}

fn invalid(kind: &'static str, loc: Vec<Value>, msg: impl Into<String>) -> Error {
    Error::Invalid(vec![FieldError {
        kind,
        loc,
        msg: msg.into(),
    }])
}

fn hex_unit(chars: &[char]) -> Option<u32> {
    match chars {
        ['\\', 'u', hex @ ..] if hex.len() >= 4 => {
            u32::from_str_radix(&hex[..4].iter().collect::<String>(), 16).ok()
        }
        _ => None,
    }
}

fn pythonic(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut quoted) = (0, false);
    while i < chars.len() {
        let rest = &chars[i..];
        let c = rest[0];
        let mut take = 1;
        if quoted && c == '\\' {
            take = 2.min(rest.len());
            if let Some(unit) = hex_unit(rest) {
                take = 6;
                let paired = (0xD800..0xDC00).contains(&unit)
                    && rest
                        .get(6..)
                        .and_then(hex_unit)
                        .is_some_and(|low| (0xDC00..0xE000).contains(&low));
                if paired {
                    take = 12;
                } else if (0xD800..0xE000).contains(&unit) {
                    out.push_str("\\uffff");
                    i += take;
                    continue;
                }
            }
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted {
            let ahead: String = rest.iter().take(9).collect();
            if let Some(word) = ["NaN", "Infinity", "-Infinity"]
                .into_iter()
                .find(|word| ahead.starts_with(word))
            {
                out.push_str(NOT_FINITE);
                i += word.len();
                continue;
            }
            if c.is_ascii_digit() || c == '-' {
                take = rest
                    .iter()
                    .take_while(|c| c.is_ascii_digit() || "+-.eE".contains(**c))
                    .count();
                let number: String = rest[..take].iter().collect();
                if number.parse::<f64>().is_ok_and(f64::is_infinite) {
                    out.push_str(NOT_FINITE);
                    i += take;
                    continue;
                }
            }
        }
        out.extend(&rest[..take.min(rest.len())]);
        i += take;
    }
    out
}

fn offset_of(text: &str, error: &serde_json::Error) -> usize {
    let before: usize = text
        .split_inclusive('\n')
        .take(error.line().saturating_sub(1))
        .map(|line| line.chars().count())
        .sum();
    if error.is_eof() {
        text.chars().count()
    } else {
        before + error.column().saturating_sub(1)
    }
}

fn body_value(body: &[u8]) -> Result<Value> {
    let text = String::from_utf8_lossy(body);
    let text = pythonic(&text);
    serde_json::from_str(&text).map_err(|error| {
        let loc = vec![json!("body"), json!(offset_of(&text, &error))];
        invalid("json_invalid", loc, "JSON decode error")
    })
}

fn from_body<T: Validate>(value: &Value) -> Result<T> {
    parse_value(value, &["body"]).map_err(Error::Invalid)
}

pub fn parse_body<T: Validate>(body: &[u8]) -> Result<T> {
    if body.is_empty() {
        return Err(invalid("missing", vec![json!("body")], "Field required"));
    }
    from_body(&body_value(body)?)
}

pub fn parse_optional_body<T: Validate>(body: &[u8]) -> Result<Option<T>> {
    if body.is_empty() {
        return Ok(None);
    }
    match body_value(body)? {
        Value::Null => Ok(None),
        value => from_body(&value).map(Some),
    }
}

pub fn query_date(text: &str) -> Result<NaiveDate> {
    let loc = || vec![json!("query"), json!("date")];
    let at = parse_at(text).map_err(|why| {
        let msg = format!("Input should be a valid date or datetime, {why}");
        invalid("date_from_datetime_parsing", loc(), msg)
    })?;
    let written = text
        .get(..10)
        .and_then(|head| head.parse::<NaiveDate>().ok());
    let (date, exact) = match (written, at) {
        (Some(date), _) => {
            let clock = text[10..].get(1..).unwrap_or_default();
            let clock = clock.split(['+', '-', 'Z', 'z']).next().unwrap_or_default();
            (date, !clock.bytes().any(|b| matches!(b, b'1'..=b'9')))
        }
        (None, At::Aware(at)) => (at.date_naive(), at.time() == NaiveTime::MIN),
        (None, At::Naive(at)) => (at.date(), at.time() == NaiveTime::MIN),
    };
    if exact {
        Ok(date)
    } else {
        Err(invalid(
            "date_from_datetime_inexact",
            loc(),
            "Datetimes provided to dates should have zero time - e.g. be exact dates",
        ))
    }
}

pub fn query_literal(name: &str, value: &str, options: &[&str]) -> Result<String> {
    let mut cx = Cx {
        loc: vec![json!("query"), json!(name)],
        ..Cx::default()
    };
    cx.literal(&value.into(), options)
        .ok_or(Error::Invalid(cx.errors))
}

fn describe(name: &str, errors: &[FieldError]) -> String {
    let count = errors.len();
    let s = if count == 1 { "" } else { "s" };
    let mut out = format!("{count} validation error{s} for {name}");
    for error in errors {
        let loc: Vec<String> = error
            .loc
            .iter()
            .map(|part| {
                part.as_str()
                    .map_or_else(|| part.to_string(), str::to_owned)
            })
            .collect();
        if !loc.is_empty() {
            out.push('\n');
            out.push_str(&loc.join("."));
        }
        out.push_str(&format!("\n  {} [type={}]", error.msg, error.kind));
    }
    out
}

pub fn from_json<T: Validate>(text: &str) -> std::result::Result<T, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| {
        format!(
            "1 validation error for {}\n  Invalid JSON: {error} [type=json_invalid]",
            T::NAME
        )
    })?;
    run(&value, &[], true).map_err(|errors| describe(T::NAME, &errors))
}
