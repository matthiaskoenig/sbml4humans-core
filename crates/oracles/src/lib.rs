//! The comparison of the Rust report with the report the python implementation produces.
//!
//! The comparison is structural: it walks two parsed JSON values and never looks at text,
//! so `1e21` and `1e+21`, or `3` and `3.0`, are the same number.

use serde_json::Value;

/// Compare `ours` with `theirs` and return the differences, an empty list where they agree.
///
/// Every difference names the JSON pointer and both values. The order of an array is
/// significant, the order of the keys of an object is not, and two numbers agree when they are
/// the same `f64`. A key present on one side only is a difference, which catches a field the
/// port forgot.
///
/// The number of a value parsed from the text of a fixture is the double that text round trips
/// to, which is what the `float_roundtrip` feature of serde_json makes of it: without it the
/// 17 significant digits python writes for a double parse to a neighbour of the double they
/// came from, and the two sides of the gate would differ on a number both sides got right.
///
/// An entry of `excluded` silences a part of the report and comes in one of two forms:
///
/// - An exact pointer, such as `/models/0/listOfRules`, which silences that pointer and
///   everything below it, and nothing else: a sibling whose pointer merely starts with the same
///   text stays compared. The entry is matched against the pointer of the walk, whose tokens are
///   escaped as RFC 6901 asks, so an entry has to carry the same escaping: a key which holds a
///   slash is `~1` in the entry, a key which holds a tilde is `~0`.
/// - A trailing segment, written `**/derivedUnits`, which silences every pointer whose last
///   segment is exactly that segment, and everything below those. It is the form for a field
///   which sits on every element, where one exact pointer per element would be unreadable. The
///   `**/` carries one segment and not a path: what follows it is compared with the last segment
///   of the pointer, which never holds a slash, so `**/listOfRules/math` names nothing.
///
/// An empty entry, or the bare `**/`, names nothing and is skipped rather than silencing the
/// whole report.
pub fn compare(ours: &Value, theirs: &Value, excluded: &[&str]) -> Vec<String> {
    let mut differences = Vec::new();
    walk("", ours, theirs, excluded, &mut differences);
    differences
}

/// Whether `entry` matches a pointer of `value`, in either of the two forms of an entry.
///
/// It is the measure of whether an entry of an exclusion list is spelled to match the report at
/// all, which the liveness of that entry does not say: an entry whose pointer both sides of the
/// gate agree on silences no difference, and so does an entry which names nothing at all because
/// it is misspelled or carries a form the matcher does not have. The segment match is exact, so
/// `**/unitsLatex` does not match `substanceUnitsLatex`, and this answers that it does not.
///
/// The pointers are the ones [`compare`] walks, the object and the array among them, so an entry
/// which names a list the report writes empty is matched as well.
pub fn names_a_pointer(entry: &str, value: &Value) -> bool {
    let mut stack = vec![(String::new(), value)];
    while let Some((pointer, value)) = stack.pop() {
        if is_excluded(&pointer, &[entry]) {
            return true;
        }
        match value {
            Value::Object(fields) => stack.extend(
                fields
                    .iter()
                    .map(|(key, value)| (format!("{pointer}/{}", escape(key)), value)),
            ),
            Value::Array(items) => stack.extend(
                items
                    .iter()
                    .enumerate()
                    .map(|(index, value)| (format!("{pointer}/{index}"), value)),
            ),
            _ => {}
        }
    }
    false
}

/// The last segment of a pointer, `None` for the pointer of the root, which has none.
fn last_segment(pointer: &str) -> Option<&str> {
    pointer.rsplit_once('/').map(|(_, last)| last)
}

/// Whether `pointer` is silenced by one of the entries of `excluded`.
fn is_excluded(pointer: &str, excluded: &[&str]) -> bool {
    excluded
        .iter()
        .any(|entry| match entry.strip_prefix("**/") {
            Some(segment) => !segment.is_empty() && last_segment(pointer) == Some(segment),
            None => {
                !entry.is_empty()
                    && (pointer == *entry
                        || pointer
                            .strip_prefix(entry)
                            .is_some_and(|rest| rest.starts_with('/')))
            }
        })
}

/// Escape a key as a JSON pointer token (RFC 6901).
fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Record a difference at `pointer`.
fn record(pointer: &str, ours: Option<&Value>, theirs: Option<&Value>, out: &mut Vec<String>) {
    let show = |v: Option<&Value>| v.map_or_else(|| "<absent>".to_string(), Value::to_string);
    let at = if pointer.is_empty() { "/" } else { pointer };
    out.push(format!(
        "{at}: ours {} but python {}",
        show(ours),
        show(theirs)
    ));
}

/// Walk both values in parallel.
fn walk(pointer: &str, ours: &Value, theirs: &Value, excluded: &[&str], out: &mut Vec<String>) {
    if is_excluded(pointer, excluded) {
        return;
    }
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, va) in a {
                let child = format!("{pointer}/{}", escape(key));
                match b.get(key) {
                    Some(vb) => walk(&child, va, vb, excluded, out),
                    None if is_excluded(&child, excluded) => {}
                    None => record(&child, Some(va), None, out),
                }
            }
            for (key, vb) in b {
                if !a.contains_key(key) {
                    let child = format!("{pointer}/{}", escape(key));
                    if !is_excluded(&child, excluded) {
                        record(&child, None, Some(vb), out);
                    }
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for i in 0..a.len().max(b.len()) {
                let child = format!("{pointer}/{i}");
                match (a.get(i), b.get(i)) {
                    (Some(va), Some(vb)) => walk(&child, va, vb, excluded, out),
                    (va, vb) => {
                        if !is_excluded(&child, excluded) {
                            record(&child, va, vb, out);
                        }
                    }
                }
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            if a.as_f64() != b.as_f64() {
                record(pointer, Some(ours), Some(theirs), out);
            }
        }
        _ => {
            if ours != theirs {
                record(pointer, Some(ours), Some(theirs), out);
            }
        }
    }
}

/// One math of the corpus with the answers of the python implementation.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct MathFixture {
    /// The MathML python feeds its latex pipeline, byte for byte.
    pub mathml: String,
    /// The Level 3 formula of libsbml.
    pub formula: String,
    /// The latex python writes, `None` for a math it cannot typeset.
    ///
    /// The generator writes what `math_info` of `mathml.py` answers, which is the `null` of the
    /// report for the two maths the python implementation cannot typeset. One entry of the fixture
    /// is such a math, the deeper of the two chains of divides the generator adds at the bound of
    /// the latex pipeline; no math of the model corpus is one.
    pub latex: Option<String>,
}

/// The maths of the corpus fixture `testdata/oracles/maths.json`, sorted by `mathml`.
pub fn load_maths() -> Vec<MathFixture> {
    #[derive(serde::Deserialize)]
    struct File {
        maths: Vec<MathFixture>,
    }
    let file: File = serde_json::from_str(include_str!("../../../testdata/oracles/maths.json"))
        .expect("maths.json parses");
    file.maths
}

fn literal_initial_value(row: &Value) -> bool {
    if row["origin"] != "initial_value" {
        return false;
    }
    let Some([line]) = row["lines"].as_array().map(Vec::as_slice) else {
        return false;
    };
    let Some(line) = line.as_str() else {
        return false;
    };
    if line.parse::<f64>().is_ok() || matches!(line, r"\mathrm{NaN}" | r"\infty" | r"-\infty") {
        return true;
    }
    let (mantissa, power) = line
        .split_once(r" \times ")
        .unwrap_or(("1", line.strip_prefix('-').unwrap_or(line)));
    mantissa.parse::<f64>().is_ok()
        && power
            .strip_prefix("10^{")
            .and_then(|exponent| exponent.strip_suffix('}'))
            .is_some_and(|exponent| exponent.parse::<i32>().is_ok())
}

/// Compare historical reports while independently checking deliberate equation additions.
/// The captured Python fixtures stay immutable: executable-export warnings used to share the
/// Math omissions list, the old printer rejected delays, and literal state values were omitted.
pub fn compare_reports(ours: &Value, theirs: &Value) -> Vec<String> {
    fn legacy_shape(ours: &mut Value, theirs: &Value) {
        if let (Some(actual), Some(expected)) = (ours.as_object_mut(), theirs.as_object()) {
            if let Some(system) = actual.get_mut("odeSystem").and_then(Value::as_object_mut) {
                if expected.get("odeSystem").is_some_and(Value::is_null)
                    && expected
                        .get("odeError")
                        .and_then(Value::as_str)
                        .is_some_and(|error| error.starts_with("The math 'delay("))
                {
                    assert!(
                        system
                            .get("exportWarnings")
                            .and_then(Value::as_array)
                            .is_some_and(|warnings| warnings.iter().any(|w| w["kind"] == "delay"))
                    );
                    assert!(
                        system
                            .values()
                            .any(|rows| rows.to_string().contains("\\\\operatorname{delay}"))
                    );
                    assert!(actual["odeError"].is_null());
                    actual.insert("odeSystem".into(), Value::Null);
                    actual.insert("odeError".into(), expected["odeError"].clone());
                } else {
                    system.remove("algebraic");
                    system.remove("expansionPlan");
                    if expected["odeSystem"].get("exportWarnings").is_none()
                        && let Some(initial) =
                            system.get_mut("initial").and_then(Value::as_array_mut)
                    {
                        initial.retain(|row| !literal_initial_value(row));
                    }
                    let warnings = system
                        .remove("exportWarnings")
                        .unwrap_or(serde_json::json!([]));
                    let unsupported = system
                        .get_mut("unsupported")
                        .and_then(Value::as_array_mut)
                        .unwrap();
                    unsupported.retain(|item| item["kind"] != "algebraic variable matching");
                    unsupported.extend(warnings.as_array().unwrap().iter().cloned());
                    unsupported.sort_by_cached_key(Value::to_string);
                    if let Some(expected_unsupported) =
                        expected["odeSystem"]["unsupported"].as_array()
                    {
                        let mut sorted = expected_unsupported.clone();
                        sorted.sort_by_cached_key(Value::to_string);
                        // Compare order using the historical ordering when the same warnings remain.
                        if *unsupported == sorted {
                            *unsupported = expected_unsupported.clone();
                        }
                    }
                }
            }
            if !expected.contains_key("conversions")
                && let Some(conversions) = actual.get("conversions").and_then(Value::as_object)
            {
                let locations = conversions.keys().cloned().collect::<Vec<_>>();
                for location in locations {
                    assert_eq!(actual["conversions"][&location]["sourceFormat"], "CellML");
                    assert!(actual["reports"][&location]["report"]["models"].is_array());
                    if expected["reports"].get(&location).is_none() {
                        actual
                            .get_mut("reports")
                            .and_then(Value::as_object_mut)
                            .unwrap()
                            .remove(&location);
                    }
                }
                actual.remove("conversions");
            }
            if !expected.contains_key("conversions")
                && actual.get("conversions") == Some(&serde_json::json!({}))
            {
                actual.remove("conversions");
            }
            for (key, value) in actual {
                if let Some(expected) = expected.get(key) {
                    legacy_shape(value, expected);
                }
            }
        } else if let (Some(actual), Some(expected)) = (ours.as_array_mut(), theirs.as_array()) {
            for (actual, expected) in actual.iter_mut().zip(expected) {
                legacy_shape(actual, expected);
            }
        }
    }
    let mut compatible = ours.clone();
    legacy_shape(&mut compatible, theirs);
    compare(&compatible, theirs, &[])
}
