//! Accessibility element tables from the client (`ax.elements`). Port of
//! `freefall/elements.py`: validating a table, the prompt lines and the
//! state text the planner and the gate read, and the store's newest table.
//! `tests/parity.rs` checks every table the suite parsed and every store it
//! fed against Python.
//!
//! The store's waits (`next_table`, `wait_for`) are async session plumbing
//! and come with the session (phase 6).
//!
//! Privacy: elements whose centre is outside the frame are dropped, so
//! nothing the screenshot does not show reaches a model through the table.

use serde_json::{Map, Value};

use std::collections::HashSet;

use freefall_pycompat::text::{is_format_char, is_printable, is_printable_char, len, lower, prefix, round, squash};

use crate::commands::{element_name, quote};

/// What the prompt may carry; the client sends at most this many.
pub const MAX_ELEMENTS: usize = 150;
/// A longer table is refused outright.
pub const MAX_WIRE_ELEMENTS: usize = 300;
pub const MAX_TEXT: usize = 200;
pub const PROMPT_VALUE_CHARS: usize = 60;
/// The text fields kept from each element, in Python's order.
pub const TEXT_KEYS: &[&str] = &[
    "title",
    "label",
    "placeholder",
    "id",
    "value",
    "help",
    "ancestor",
    "dialog",
];
/// Password field roles (macOS AXSecureTextField, AT-SPI password text):
/// listed by role and frame only.
pub const SECURE_ROLES: &[&str] = &["AXSecureTextField", "password text", "password"];
/// A filled card, code, identity or recovery field is a plain text field,
/// so the secure-role rule does not cover it. Its name and frame stay, but
/// its value never reaches the planner prompt or the state text, as
/// Python's `sensitive_value`. Only the element's own name counts, or its
/// ancestor when it has no name of its own; help and dialog text never
/// count, so one payment sheet cannot hide every field in it. Phrases
/// match squashed, but a neighbouring stem ("Name on credit card", "API
/// key name") keeps its value.
pub const SENSITIVE_VALUE_PHRASES: &[&str] = &[
    "cardnumber",
    "securitycode",
    "verificationcode",
    "onetimecode",
    "authenticationcode",
    "socialsecurity",
    "routingnumber",
    "sortcode",
    "seedphrase",
    "recoveryphrase",
    "privatekey",
    "secretkey",
    "medicalrecordnumber",
    "insuranceid",
    "accountnumber",
];
const SENSITIVE_VALUE_ENDINGS: &[&str] = &["creditcard", "debitcard", "apikey", "accesstoken", "passportnumber"];
const SENSITIVE_VALUE_WORDS: &[&str] = &[
    "otp",
    "ssn",
    "cvv",
    "cvc",
    "cvv2",
    "cvc2",
    "iban",
    "authenticator",
    "2fa",
    "dob",
];
/// A long number in a field named as an ordinary number is that number.
const ORDINARY_NUMBER_WORDS: &[&str] = &[
    "order",
    "tracking",
    "phone",
    "imei",
    "barcode",
    "isbn",
    "ean",
    "timestamp",
    "serial",
    "reference",
    "invoice",
    "confirmation",
    "booking",
];
const OWN_NAME_KEYS: &[&str] = &["title", "label", "placeholder", "id"];

fn squash_name(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Python's `_words`: split on punctuation and camelCase humps. A list,
/// not a set, so "PIN PIN PIN" counts three in both brains.
fn name_words(name: &str) -> Vec<String> {
    let mut words = vec![];
    let mut cur = String::new();
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                words.push(lower(&cur));
                cur = String::new();
            }
        } else if cur.chars().last().is_some_and(char::is_lowercase) && ch.is_uppercase() {
            words.push(lower(&cur));
            cur = ch.to_string();
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        words.push(lower(&cur));
    }
    words
}

fn luhn(digits: &[u32]) -> bool {
    let mut total = 0;
    for (i, d) in digits.iter().rev().enumerate() {
        let mut d = *d;
        if i % 2 == 1 {
            d = if d > 4 { d * 2 - 9 } else { d * 2 };
        }
        total += d;
    }
    total % 10 == 0
}

/// A known card brand's IIN prefix at that brand's length. Luhn alone
/// passes about one in ten long numbers, so the shape needs the prefix.
fn card_brand(digits: &str) -> bool {
    let n = digits.len();
    let p = |k: usize| digits[..k].parse::<u32>().unwrap_or(0);
    let (p2, p3, p4, p6) = (p(2), p(3), p(4), p(6));
    (digits.starts_with('4') && [13, 16, 19].contains(&n)) // Visa
        || ((51..=55).contains(&p2) || (2221..=2720).contains(&p4)) && n == 16 // Mastercard
        || [34, 37].contains(&p2) && n == 15 // Amex
        || (p4 == 6011 || p2 == 65 || (644..=649).contains(&p3) || (622126..=622925).contains(&p6))
            && [16, 19].contains(&n) // Discover
        || ((300..=305).contains(&p3) || [36, 38, 39].contains(&p2)) && [14, 16].contains(&n) // Diners
        || p2 == 35 && (16..=19).contains(&n) // JCB (a 15-digit IMEI starting 35 stays)
        || p2 == 62 && (16..=19).contains(&n) // UnionPay
        || [5018, 5019, 5020, 5038, 5893, 6304, 6759, 6761, 6762, 6763].contains(&p4)
            && (13..=19).contains(&n) // Maestro and Dankort (5019)
        || (2200..=2204).contains(&p4) && n == 16 // Mir
        || ([60, 65, 81, 82].contains(&p2) || p3 == 508) && n == 16 // RuPay
        || ((506099..=506198).contains(&p6) || (650002..=650027).contains(&p6))
            && [16, 19].contains(&n) // Verve
        || p4 == 9792 && n == 16 // Troy
        || [
            401178, 401179, 431274, 438935, 451416, 457393, 457631, 457632, 504175, 627780,
            636297, 636368,
        ]
        .contains(&p6)
            && n == 16 // Elo
        || ((506699..=506778).contains(&p6) || (509000..=509999).contains(&p6)) && n == 16 // Elo
        || ((650031..=650051).contains(&p6)
            || (650405..=650439).contains(&p6)
            || (650485..=650598).contains(&p6))
            && n == 16 // Elo
        || ((650700..=650727).contains(&p6) || (650901..=650920).contains(&p6)) && n == 16 // Elo
        || ((651652..=651679).contains(&p6)
            || (655000..=655019).contains(&p6)
            || (655021..=655058).contains(&p6))
            && n == 16 // Elo
        || (p6 == 606282 || p4 == 3841) && [16, 19].contains(&n) // Hipercard
}

fn card_shaped(value: &str) -> bool {
    if !value.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == '-') {
        return false;
    }
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    let nums: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    (13..=19).contains(&digits.len()) && card_brand(&digits) && luhn(&nums)
}

fn ssn_shaped(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 3
        && [3, 2, 4]
            .iter()
            .zip(&parts)
            .all(|(n, p)| p.len() == *n && p.chars().all(|c| c.is_ascii_digit()))
}

/// ISO 13616: country, check digits, and the mod-97 test. Printed IBANs
/// group by four; any other spacing is free text, not an IBAN.
fn iban_shaped(value: &str) -> bool {
    let groups: Vec<&str> = value.split(' ').collect();
    if groups.len() > 1
        && (!groups[..groups.len() - 1].iter().all(|g| g.len() == 4)
            || !(1..=4).contains(&groups[groups.len() - 1].len()))
    {
        return false;
    }
    let compact: String = groups.concat().to_uppercase();
    if !(compact.is_ascii()
        && compact.chars().all(|c| c.is_ascii_alphanumeric())
        && (15..=34).contains(&compact.len())
        && compact[..2].chars().all(|c| c.is_ascii_alphabetic())
        && compact[2..4].chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let rearranged = format!("{}{}", &compact[4..], &compact[..4]);
    let mut remainder = 0u32;
    for ch in rearranged.chars() {
        let n = ch.to_digit(10).unwrap_or_else(|| ch as u32 - 55); // A=10 .. Z=35
        remainder = (remainder * if n < 10 { 10 } else { 100 } + n) % 97;
    }
    remainder == 1
}

fn name_is_sensitive(words: &[String], squashed: &str, value: &str) -> bool {
    let has = |w: &str| words.iter().any(|x| x == w);
    if words.iter().any(|w| SENSITIVE_VALUE_WORDS.contains(&w.as_str())) {
        return true;
    }
    if SENSITIVE_VALUE_PHRASES.iter().any(|p| squashed.contains(p)) {
        return true;
    }
    if SENSITIVE_VALUE_ENDINGS
        .iter()
        .any(|e| squashed.strip_suffix(e).is_some_and(|pre| !pre.ends_with("nameon")))
    {
        return true;
    }
    let pair = |a: &str, b: &str| words.windows(2).any(|w| w[0] == a && w[1] == b);
    if pair("tax", "id")
        || pair("national", "insurance")
        || pair("two", "factor")
        || (pair("date", "of") && has("birth"))
    {
        return true;
    }
    if has("license") && (has("driver") || has("drivers") || has("driving")) {
        return true;
    }
    // A seed phrase field, not the keyboard sense of mnemonic ("Alt+F").
    if has("mnemonic") && value.split_whitespace().count() >= 3 {
        return true;
    }
    let digits: String = value.chars().filter(|c| *c != ' ' && *c != '-').collect();
    let short_code = digits.chars().all(|c| c.is_ascii_digit()) && (4..=8).contains(&digits.len());
    let words_ref: Vec<&str> = words.iter().map(String::as_str).collect();
    // A PIN field holding digits, not "Pin to top", "Pin name" or a map pin.
    if short_code
        && matches!(
            words_ref.as_slice(),
            ["pin"] | ["pin", "code"] | ["pin", "number"] | ["enter", "pin"] | ["your", "pin"]
        )
    {
        return true;
    }
    // A bare "Code" holding a short numeric code, not a promo or area code.
    short_code
        && has("code")
        && !["promo", "coupon", "area", "postal", "zip", "country", "discount"]
            .iter()
            .any(|w| has(w))
}

/// Python's `sensitive_value`: a filled secret a plain field is holding.
pub fn sensitive_value(el: &Map<String, Value>) -> bool {
    let Some(value) = el.get("value").and_then(Value::as_str) else {
        return false;
    };
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    let own_names: Vec<&str> = OWN_NAME_KEYS
        .iter()
        .filter_map(|k| el.get(*k).and_then(Value::as_str))
        .filter(|n| !n.trim().is_empty())
        .collect();
    let mut names: Vec<&str> = OWN_NAME_KEYS
        .iter()
        .filter_map(|k| el.get(*k).and_then(Value::as_str))
        .filter(|n| !n.trim().is_empty())
        .collect();
    if names.is_empty()
        && let Some(ancestor) = el.get("ancestor").and_then(Value::as_str)
        && !ancestor.trim().is_empty()
    {
        names.push(ancestor);
    }
    let named: Vec<(Vec<String>, String)> = names.iter().map(|n| (name_words(n), squash_name(n))).collect();
    if ssn_shaped(value) || iban_shaped(value) {
        return true;
    }
    // The ordinary-number skip reads only the element's own name: a
    // section heading like "Booking details" must not turn the card
    // rule off for every unnamed field under it.
    let ordinary = own_names.iter().any(|name| {
        name_words(name)
            .iter()
            .any(|w| ORDINARY_NUMBER_WORDS.contains(&w.as_str()))
    });
    if !ordinary && card_shaped(value) {
        return true;
    }
    named
        .iter()
        .any(|(words, squashed)| name_is_sensitive(words, squashed, value))
}
/// The open menu, popover, sheet or dialog an element sits in.
pub const LAYERS: &[&str] = &["menu", "popover", "sheet", "dialog"];

/// `_clean_text`: one line of printable text, at most 200 characters, or
/// None when empty or not a string. Format characters (zero-width space
/// and joiners, soft hyphen, direction marks) are dropped, other
/// non-printable characters become spaces, so "Se\u{200b}nd" reads as Send.
pub fn clean_text(v: Option<&Value>) -> Option<String> {
    let v = v?.as_str()?;
    let printable: String;
    let v = if is_printable(v) {
        v
    } else {
        printable = v
            .chars()
            .filter_map(|c| {
                if is_printable_char(c) {
                    Some(c)
                } else if is_format_char(c) {
                    None
                } else {
                    Some(' ')
                }
            })
            .collect();
        &printable
    };
    let out = prefix(&squash(v), MAX_TEXT).to_string();
    (!out.is_empty()).then_some(out)
}

/// `_int`: a JSON integer (not a float, not a bool) in the i32 range.
fn int(v: Option<&Value>) -> Option<i64> {
    let n = v?.as_i64()?;
    (-(1 << 31)..(1 << 31)).contains(&n).then_some(n)
}

/// `element_role`: AXButton -> button, AXTextField -> textfield.
pub fn element_role(el: &Map<String, Value>) -> String {
    let r = el.get("role").and_then(Value::as_str).unwrap_or("");
    let r = lower(r.strip_prefix("AX").unwrap_or(r));
    if r.is_empty() { "element".into() } else { r }
}

/// A validated table (`ElementTable`). Elements keep the client's order.
#[derive(Debug, Clone, PartialEq)]
pub struct ElementTable {
    /// The client's id for this table; element commands carry it back.
    pub table: String,
    pub frame_seq: i64,
    /// The frame size the rects are in.
    pub width: i64,
    pub height: i64,
    pub elements: Vec<(i64, Map<String, Value>)>,
    pub truncated: bool,
}

fn get_int(el: &Map<String, Value>, k: &str) -> i64 {
    el.get(k).and_then(Value::as_i64).unwrap_or(0)
}

impl ElementTable {
    pub fn get(&self, n: i64) -> Option<&Map<String, Value>> {
        self.elements.iter().find(|(k, _)| *k == n).map(|(_, el)| el)
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn fits(&self, width: i64, height: i64) -> bool {
        (self.width, self.height) == (width, height)
    }

    /// `lines`: compact prompt lines, `#2 button "Search" @734,144`. The
    /// point is the element's centre in the space the model writes
    /// (`pixels`, or `norm1000` for the 0-1000 grid).
    pub fn lines(&self, space: &str, limit: usize) -> Vec<String> {
        let mut out = vec![];
        for (n, el) in self.elements.iter().take(limit) {
            let (mut cx, mut cy) = (
                get_int(el, "x") + get_int(el, "w").div_euclid(2),
                get_int(el, "y") + get_int(el, "h").div_euclid(2),
            );
            if space == "norm1000" {
                cx = round(cx as f64 * 1000.0 / self.width.max(1) as f64);
                cy = round(cy as f64 * 1000.0 / self.height.max(1) as f64);
            }
            let name = element_name(&Value::Object(el.clone()));
            let mut line = format!("#{n} {}", element_role(el));
            if !name.is_empty() {
                line += &format!(" {}", quote(prefix(&name, PROMPT_VALUE_CHARS)));
            }
            if let Some(value) = el.get("value").and_then(Value::as_str)
                && !value.is_empty()
                && value != name
            {
                line += &format!(" = {}", quote(prefix(value, PROMPT_VALUE_CHARS)));
            }
            if el.get("enabled") == Some(&Value::Bool(false)) {
                line += " (disabled)";
            }
            if let Some(layer) = el.get("layer").and_then(Value::as_str)
                && !layer.is_empty()
            {
                line += &format!(" (in open {layer})");
            }
            out.push(format!("{line} @{cx},{cy}"));
        }
        out
    }

    /// `state_text`: names and values for a decision question.
    pub fn state_text(&self, limit: usize) -> String {
        let mut parts = vec![];
        for (_, el) in self.elements.iter().take(limit) {
            let name = element_name(&Value::Object(el.clone()));
            let value = el.get("value").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() && value.is_empty() {
                continue;
            }
            let mut s = if name.is_empty() {
                element_role(el)
            } else {
                format!("{} {}", element_role(el), quote(prefix(&name, 40)))
            };
            if !value.is_empty() && value != name {
                s += &format!(" = {}", quote(prefix(value, PROMPT_VALUE_CHARS)));
            }
            parts.push(s);
        }
        parts.join("; ")
    }
}

/// `parse_table`: validate an `ax.elements` payload, keeping the elements
/// whose centre lies inside the frame, at most MAX_ELEMENTS in the client's
/// order. The error is Python's ValueError text.
pub fn parse_table(data: &Map<String, Value>) -> Result<ElementTable, &'static str> {
    let table = match data.get("table") {
        Some(Value::String(t)) if (1..=64).contains(&len(t)) && is_printable(t) => t.clone(),
        _ => return Err("invalid element table id"),
    };
    let seq = match int(data.get("frame_seq")) {
        Some(s) if s >= 0 => s,
        _ => return Err("invalid element table frame_seq"),
    };
    let (w, h) = match data.get("frame").and_then(Value::as_array).map(Vec::as_slice) {
        Some([a, b]) => match (int(Some(a)), int(Some(b))) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
            _ => return Err("invalid element table frame size"),
        },
        _ => return Err("invalid element table frame size"),
    };
    let els = match data.get("elements").and_then(Value::as_array) {
        Some(els) if els.len() <= MAX_WIRE_ELEMENTS => els,
        _ => return Err("invalid or oversized element list"),
    };
    let mut out: Vec<(i64, Map<String, Value>)> = vec![];
    let mut seen: HashSet<i64> = HashSet::new();
    for e in els {
        let e = e.as_object().ok_or("invalid element")?;
        let n = int(e.get("n"));
        let role = clean_text(e.get("role"));
        let b: Vec<Option<i64>> = ["x", "y", "w", "h"].iter().map(|k| int(e.get(*k))).collect();
        let (Some(n), Some(role), [Some(x), Some(y), Some(ew), Some(eh)]) = (n, role, b.as_slice()) else {
            return Err("invalid element");
        };
        let (x, y, ew, eh) = (*x, *y, *ew, *eh);
        if n < 1 || !seen.insert(n) {
            return Err("invalid element");
        }
        let (cx, cy) = (x + ew.div_euclid(2), y + eh.div_euclid(2));
        if ew <= 0 || eh <= 0 || !((0..w).contains(&cx) && (0..h).contains(&cy)) {
            continue; // not on the frame: the model cannot see it
        }
        let mut el = Map::new();
        el.insert("role".into(), Value::String(prefix(&role, 64).to_string()));
        for (k, v) in [("x", x), ("y", y), ("w", ew), ("h", eh)] {
            el.insert(k.into(), Value::from(v));
        }
        // A password field is listed by role and frame only, so the gate can
        // name it; whatever text a client sent with it is dropped.
        let keys: &[&str] = if SECURE_ROLES.contains(&role.as_str()) {
            &[]
        } else {
            TEXT_KEYS
        };
        for k in keys {
            if let Some(v) = clean_text(e.get(*k)) {
                el.insert((*k).into(), Value::String(v));
            }
        }
        if sensitive_value(&el) {
            el.remove("value");
        }
        if e.get("enabled") == Some(&Value::Bool(false)) {
            el.insert("enabled".into(), Value::Bool(false));
        }
        if let Some(Value::String(layer)) = e.get("layer")
            && LAYERS.contains(&layer.as_str())
        {
            el.insert("layer".into(), Value::String(layer.clone()));
        }
        out.push((n, el));
        if out.len() >= MAX_ELEMENTS {
            break;
        }
    }
    let capped = out.len() >= MAX_ELEMENTS && els.len() > out.len();
    Ok(ElementTable {
        table,
        frame_seq: seq,
        width: w,
        height: h,
        elements: out,
        truncated: data.get("truncated") == Some(&Value::Bool(true)) || capped,
    })
}

/// A JSON value as Python compares it with an int: numbers by value, a
/// bool as 0 or 1.
fn py_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

/// The newest table from the client (`ElementStore`, without its waits).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ElementStore {
    pub latest: Option<ElementTable>,
    pub received: i64,
}

impl ElementStore {
    pub fn put(&mut self, table: ElementTable) {
        self.latest = Some(table);
        self.received += 1;
    }

    /// `receive`: a full table, or `unchanged: true` saying the table it
    /// names still holds for a newer frame. A malformed table is refused
    /// and leaves the store as it was.
    pub fn receive(&mut self, data: &Map<String, Value>) -> Result<(), &'static str> {
        if data.get("unchanged") == Some(&Value::Bool(true)) {
            if let Some(t) = &mut self.latest
                && data.get("table").and_then(Value::as_str) == Some(t.table.as_str())
                && let Some(seq) = int(data.get("frame_seq"))
                && let Some([a, b]) = data.get("frame").and_then(Value::as_array).map(Vec::as_slice)
                && py_number(a) == Some(t.width as f64)
                && py_number(b) == Some(t.height as f64)
            {
                t.frame_seq = t.frame_seq.max(seq);
                self.received += 1;
            }
            return Ok(());
        }
        self.put(parse_table(data)?);
        Ok(())
    }

    pub fn clear(&mut self) {
        self.latest = None;
    }

    pub fn for_frame(&self, width: i64, height: i64) -> Option<&ElementTable> {
        self.latest.as_ref().filter(|t| t.fits(width, height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_table_drops_offscreen_elements_and_format_characters() {
        let t = parse_table(&obj(json!({
            "table": "t1", "frame_seq": 3, "frame": [400, 300],
            "elements": [
                {"n": 1, "role": "AXButton", "title": "Se\u{200b}nd", "x": 10, "y": 10, "w": 40, "h": 20},
                {"n": 2, "role": "AXButton", "title": "Hidden", "x": 900, "y": 10, "w": 40, "h": 20},
                {"n": 3, "role": "AXTextField", "value": "a\tb", "enabled": false, "layer": "sheet",
                 "x": 0, "y": 100, "w": 200, "h": 20},
            ],
        })))
        .unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t.get(1).unwrap()["title"], "Send");
        assert_eq!(
            t.lines("pixels", MAX_ELEMENTS),
            vec![
                "#1 button \"Send\" @30,20".to_string(),
                "#3 textfield = \"a b\" (disabled) (in open sheet) @100,110".to_string(),
            ]
        );
        assert_eq!(t.lines("norm1000", 1), vec!["#1 button \"Send\" @75,67".to_string()]);
        assert_eq!(t.state_text(40), "button \"Send\"; textfield = \"a b\"");
    }

    #[test]
    fn duplicate_numbers_are_refused_even_when_the_first_is_offscreen() {
        let onscreen = json!({"n": 1, "role": "AXButton", "title": "Save", "x": 10, "y": 10, "w": 40, "h": 20});
        let offscreen_first = json!({"n": 1, "role": "AXButton", "title": "Save", "x": -50, "y": 10, "w": 40, "h": 20});
        for first in [&offscreen_first, &onscreen] {
            let d = obj(json!({
                "table": "t", "frame_seq": 1, "frame": [400, 300],
                "elements": [first, onscreen],
            }));
            assert_eq!(parse_table(&d), Err("invalid element"));
        }
        let single = obj(json!({
            "table": "t", "frame_seq": 1, "frame": [400, 300],
            "elements": [onscreen],
        }));
        assert!(parse_table(&single).is_ok());
    }

    #[test]
    fn malformed_tables_are_refused() {
        let ok = json!({"table": "t", "frame_seq": 0, "frame": [10, 10], "elements": []});
        assert!(parse_table(&obj(ok.clone())).is_ok());
        for (k, v, why) in [
            ("table", json!(""), "invalid element table id"),
            ("frame_seq", json!(1.0), "invalid element table frame_seq"),
            ("frame", json!([10, true]), "invalid element table frame size"),
            ("elements", json!([{"n": 1}]), "invalid element"),
        ] {
            let mut d = obj(ok.clone());
            d.insert(k.into(), v);
            assert_eq!(parse_table(&d), Err(why), "{k}");
        }
    }

    #[test]
    fn sensitive_filled_values_never_reach_the_table() {
        for (title, value) in [
            ("Card number", "4111 1111 1111 1111"),
            ("Verification code", "123456"),
            ("Social Security number", "123-45-6789"),
            ("Number", "4111 1111 1111 1111"),
        ] {
            let t = parse_table(&obj(json!({
                "table": "t1", "frame_seq": 3, "frame": [400, 300],
                "elements": [
                    {"n": 1, "role": "AXTextField", "title": title, "value": value,
                     "x": 10, "y": 10, "w": 80, "h": 20},
                ],
            })))
            .unwrap();
            let el = t.get(1).unwrap();
            assert_eq!(el["title"], title, "{title}");
            assert!(!el.contains_key("value"), "{title}: {el:?}");
            assert!(!t.lines("pixels", MAX_ELEMENTS).join(" ").contains(value), "{title}");
            assert!(!t.state_text(40).contains(value), "{title}");
        }
        let t = parse_table(&obj(json!({
            "table": "t1", "frame_seq": 3, "frame": [400, 300],
            "elements": [
                {"n": 1, "role": "AXTextField", "title": "Search", "value": "shoes",
                 "x": 10, "y": 10, "w": 80, "h": 20},
            ],
        })))
        .unwrap();
        assert_eq!(t.get(1).unwrap()["value"], "shoes");
    }

    #[test]
    fn sensitive_values_hide_secrets_not_ordinary_fields() {
        // The review cases, same verdicts as Python.
        for (title, value) in [
            ("Number", "378282246310005"),
            ("Number", "DE89 3704 0044 0532 0130 00"),
            ("Code", "482913"),
            ("2FA code", "482913"),
            ("Enter the 6-digit code we sent you", "482913"),
            ("Authenticator", "482913"),
            ("Account number", "12345678"),
            ("Tax ID", "12-3456789"),
            ("National insurance number", "QQ123456C"),
            ("Driver's license", "D1234567"),
            ("Date of birth", "1990-01-01"),
            ("Credit card", "4111111111111111"),
            ("API key", "sk-live-abc"),
            ("Mnemonic", "legal winner thank year wave sausage"),
            ("Account", "DE89370400440532013000"),
            ("Card", "2200000000000004"),
            ("Card", "8100000000000002"),
            ("Card", "5060990000000008"),
            ("Card", "9792000000000003"),
            ("Card", "6362970000000003"),
            ("Card", "6062820000000003"),
            ("Card", "5019000000000008"),
            ("OpenAI API key", "sk-live-abc"),
            ("Personal access token", "ghp_abc"),
            ("CVV2", "123"),
            ("CVC2", "123"),
            ("PIN number", "1234"),
            ("Your PIN", "1234"),
        ] {
            let el = obj(json!({"title": title, "value": value}));
            assert!(sensitive_value(&el), "{title}");
        }
        for (title, value) in [
            ("Search", "TV 55 inch samsung"),
            ("Address", "CA 94105 San Francisco"),
            ("Notes", "My 12 cats are lovely"),
            ("Order", "6356266702752"),
            ("Timestamp", "1606231409593"),
            ("Barcode", "4061675269334"),
            ("Tracking", "1330 2094 2178 268"),
            ("IMEI", "353095051716654"),
            ("Name on credit card", "Jane Doe"),
            ("Credit card nickname", "Travel"),
            ("API key name", "prod"),
            ("Access token expiry", "2027-01-01"),
            ("Mnemonic", "Alt+F"),
            ("Pin", "Office"),
            ("Pin name", "Home"),
            ("PIN PIN PIN", "1234"),
            ("Promo code", "123456"),
            ("Number", "١٢٣-٤٥-٦٧٨٩"),
        ] {
            let el = obj(json!({"title": title, "value": value}));
            assert!(!sensitive_value(&el), "{title}");
        }
        let el = obj(json!({
            "title": "Email", "value": "jane@example.com",
            "dialog": "Payment details. Enter your card number, CVV and billing address.",
        }));
        assert!(!sensitive_value(&el));
        let el = obj(json!({"value": "4111", "ancestor": "Card number"}));
        assert!(sensitive_value(&el));
        // An ordinary-number heading does not turn the card rule off for
        // an unnamed field under it.
        let el = obj(json!({"value": "4111111111111111", "ancestor": "Booking details"}));
        assert!(sensitive_value(&el));
        let el = obj(json!({"title": "Booking reference", "value": "4111111111111111"}));
        assert!(!sensitive_value(&el));
    }

    #[test]
    fn roles_lower_like_python() {
        // U+1C89 is a capital only since Unicode 16: Python 3.13 keeps it.
        let el = obj(json!({"role": "AX\u{1c89}Button"}));
        assert_eq!(element_role(&el), "\u{1c89}button");
        assert_eq!(element_role(&obj(json!({"role": "AX"}))), "element");
    }
}
