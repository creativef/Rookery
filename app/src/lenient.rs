// Rookery — reading a workspace saved by a newer Rookery.
//
// A newer version may save a value this one doesn't know yet: a new
// appearance, a new kind of step. One such value must never make the whole
// workspace count as damaged. Each unknown value is read as its default
// here, the original is kept, and it is put back in place when the
// workspace is saved, so the newer version finds it again.

use serde::de::DeserializeOwned;
use serde_json::Value;

/// One value this version didn't know: where it was, what it said, and what
/// was used instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Fallback {
    pub pointer: String,
    pub original: Value,
    pub used: Value,
    /// An item of a list with no stand-in that fits: left out here, and put
    /// back in its place on save.
    pub removed: bool,
}

/// The most unknown values read in one workspace before giving up.
const MOST: usize = 200;

/// Read `text`, putting the default in place of each value this version
/// doesn't know. The fallbacks say what was replaced.
pub fn read<T: DeserializeOwned>(text: &str) -> Result<(T, Vec<Fallback>), String> {
    let mut err = match serde_json::from_str::<T>(text) {
        Ok(t) => return Ok((t, Vec::new())),
        Err(e) if e.to_string().starts_with("unknown variant") => e,
        Err(e) => return Err(e.to_string()),
    };
    let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut text = text.to_string();
    let mut kept: Vec<Fallback> = Vec::new();
    // the choices at each replaced spot, and which one is in place now
    let mut tried: Vec<(String, Vec<String>, usize)> = Vec::new();
    for _ in 0..MOST * 4 {
        let msg = err.to_string();
        let at = offset(&text, err.line(), err.column());
        let Some((pointer, _)) = pointer_at(&text, at) else { return Err(msg) };
        let choice = if msg.starts_with("unknown variant") {
            let Some(choices) = expected(&msg) else { return Err(msg) };
            if kept.len() >= MOST || tried.iter().any(|(p, _, _)| *p == pointer) {
                return Err(msg);
            }
            tried.push((pointer.clone(), choices.clone(), 0));
            choices[0].clone()
        } else if let Some(t) = tried.iter_mut().find(|(p, _, _)| *p == pointer) {
            // a plain name where a variant with data belongs: the next one
            t.2 += 1;
            match t.1.get(t.2) {
                Some(c) => c.clone(),
                None => {
                    // nothing fits: an item of a list is left out for now
                    let (parent, index) = pointer.rsplit_once('/').unwrap_or(("", ""));
                    match v.pointer_mut(parent) {
                        Some(Value::Array(list)) => match index.parse::<usize>() {
                            Ok(i) if i < list.len() => {
                                list.remove(i);
                            }
                            _ => return Err(msg),
                        },
                        // an entry of a map (parts by message, say)
                        Some(Value::Object(map)) => {
                            if map.remove(&index.replace("~1", "/").replace("~0", "~")).is_none() {
                                return Err(msg);
                            }
                        }
                        _ => return Err(msg),
                    }
                    let f = kept.iter_mut().find(|f| f.pointer == pointer).expect("replaced before");
                    f.removed = true;
                    f.used = Value::Null;
                    // the next item moves into this spot: its own story
                    let moved = f.clone();
                    kept.retain(|k| k.pointer != pointer);
                    kept.push(moved);
                    tried.retain(|(p, _, _)| *p != pointer);
                    text = serde_json::to_string(&v).map_err(|e| e.to_string())?;
                    match serde_json::from_str::<T>(&text) {
                        Ok(t) => return Ok((t, kept)),
                        Err(e) => err = e,
                    }
                    continue;
                }
            }
        } else {
            return Err(msg);
        };
        let Some(slot) = v.pointer_mut(&pointer) else { return Err(msg) };
        let used = Value::String(choice);
        let original = std::mem::replace(slot, used.clone());
        match kept.iter_mut().find(|f| f.pointer == pointer) {
            Some(f) => f.used = used, // the first original is the one kept
            None => kept.push(Fallback { pointer, original, used, removed: false }),
        }
        text = serde_json::to_string(&v).map_err(|e| e.to_string())?;
        match serde_json::from_str::<T>(&text) {
            Ok(t) => return Ok((t, kept)),
            Err(e) => err = e,
        }
    }
    Err(err.to_string())
}

/// From "unknown variant `X`, expected one of `A`, `B`": [A, B]. With a
/// single choice serde says "expected `A`".
fn expected(msg: &str) -> Option<Vec<String>> {
    let rest = &msg[msg.find("expected")?..];
    let out: Vec<String> = rest.split('`').skip(1).step_by(2).map(String::from).collect();
    (!out.is_empty()).then_some(out)
}

/// serde_json's line and column (both from 1) as a byte offset.
fn offset(text: &str, line: usize, column: usize) -> usize {
    let mut at = 0;
    for (n, l) in text.split_inclusive('\n').enumerate() {
        if n + 1 == line {
            return (at + column).min(text.len());
        }
        at += l.len();
    }
    text.len()
}

/// The JSON pointer of the value being read at byte `at`, and whether `at`
/// is inside an object key (a variant with data, saved as {"Name": ...}).
fn pointer_at(text: &str, at: usize) -> Option<(String, bool)> {
    enum Frame {
        Obj(Option<String>),
        Arr(usize),
    }
    let b = text.as_bytes();
    let mut stack: Vec<Frame> = Vec::new();
    let mut expect_key = false;
    let mut i = 0;
    let mut last_value_start: Option<(Vec<String>, bool)> = None;
    let path = |stack: &Vec<Frame>| -> Vec<String> {
        stack
            .iter()
            .filter_map(|f| match f {
                Frame::Obj(Some(k)) => Some(k.replace('~', "~0").replace('/', "~1")),
                Frame::Obj(None) => None,
                Frame::Arr(n) => Some(n.to_string()),
            })
            .collect()
    };
    while i < b.len() && i < at {
        match b[i] {
            b'{' => {
                last_value_start = Some((path(&stack), false));
                stack.push(Frame::Obj(None));
                expect_key = true;
            }
            b'[' => {
                last_value_start = Some((path(&stack), false));
                stack.push(Frame::Arr(0));
                expect_key = false;
            }
            b'}' | b']' => {
                stack.pop();
                expect_key = false;
            }
            b',' => match stack.last_mut() {
                Some(Frame::Arr(n)) => *n += 1,
                Some(Frame::Obj(k)) => {
                    *k = None;
                    expect_key = true;
                }
                None => {}
            },
            b':' => expect_key = false,
            b'"' => {
                // read the string
                let start = i;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let raw = &text[start..(i + 1).min(text.len())];
                if expect_key {
                    let key: String = serde_json::from_str(raw).unwrap_or_default();
                    // a key: the value read is the object that holds it
                    let mut p = path(&stack);
                    if let Some(Frame::Obj(k)) = stack.last_mut() {
                        *k = Some(key);
                    }
                    let _ = &mut p;
                    let holder = {
                        let mut s = path(&stack);
                        s.pop();
                        s
                    };
                    last_value_start = Some((holder, true));
                } else {
                    last_value_start = Some((path(&stack), false));
                }
            }
            _ => {}
        }
        i += 1;
    }
    let (parts, key) = last_value_start?;
    Some((parts.iter().map(|p| format!("/{p}")).collect(), key))
}

/// Put the kept originals back into a workspace about to be saved, where the
/// value there is still the stand-in (a value changed since is left alone).
pub fn restore(v: &mut Value, kept: &[Fallback]) {
    // left-out items go back last-first, so each lands where it was
    for f in kept.iter().rev().filter(|f| f.removed) {
        let (parent, index) = f.pointer.rsplit_once('/').unwrap_or(("", ""));
        match v.pointer_mut(parent) {
            Some(Value::Array(list)) => {
                if let Ok(i) = index.parse::<usize>() {
                    let i = i.min(list.len());
                    list.insert(i, f.original.clone());
                }
            }
            Some(Value::Object(map)) => {
                let key = index.replace("~1", "/").replace("~0", "~");
                map.entry(key).or_insert_with(|| f.original.clone());
            }
            _ => {}
        }
    }
    for f in kept.iter().filter(|f| !f.removed) {
        if let Some(slot) = v.pointer_mut(&f.pointer) {
            if *slot == f.used {
                *slot = f.original.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persist::Persist;

    fn demo() -> Value {
        serde_json::to_value(Persist::from_app(&crate::model::App::demo())).unwrap()
    }

    /// Every string in the saved workspace, and every one-key object (how a
    /// variant with data is saved), as a JSON pointer.
    fn spots(v: &Value, at: String, out: &mut Vec<(String, bool)>) {
        match v {
            Value::String(_) => out.push((at, false)),
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    spots(x, format!("{at}/{i}"), out);
                }
            }
            Value::Object(o) => {
                if o.len() == 1 && o.keys().next().is_some_and(|k| k.chars().next().is_some_and(|c| c.is_ascii_uppercase())) {
                    out.push((at.clone(), true));
                }
                for (k, x) in o {
                    spots(x, format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")), out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn an_unknown_value_in_any_field_reads_as_its_default_and_is_kept_for_the_newer_version() {
        let base = demo();
        let mut at = Vec::new();
        spots(&base, String::new(), &mut at);
        assert!(at.len() > 50, "{}", at.len());
        let mut unknown = 0;
        for (p, tagged) in &at {
            let mut v = base.clone();
            let newer = if *tagged { serde_json::json!({"ZzFromANewerRookery": {"x": 1}}) } else { Value::String("ZzFromANewerRookery".into()) };
            *v.pointer_mut(p).unwrap() = newer.clone();
            let text = serde_json::to_string(&v).unwrap();
            let (read, kept) = read::<Persist>(&text).unwrap_or_else(|e| panic!("{p}: {e}"));
            if kept.is_empty() {
                continue; // free text: read as it was
            }
            unknown += 1;
            assert!(kept.iter().any(|f| f.original == newer), "{p}: {kept:?}");
            // saved again, the newer value is back where it was
            let mut out = serde_json::to_value(&read).unwrap();
            restore(&mut out, &kept);
            assert_eq!(out.pointer(p), Some(&newer), "{p}");
        }
        // the appearance, providers, states, kinds, columns, steps...
        assert!(unknown >= 20, "only {unknown} enum fields were found");
    }

    #[test]
    fn a_value_changed_since_is_not_overwritten_by_the_kept_original() {
        let mut v = demo();
        *v.pointer_mut("/appearance").unwrap() = Value::String("Clock2".into());
        let (mut read, kept) = read::<Persist>(&serde_json::to_string(&v).unwrap()).unwrap();
        assert_eq!(kept.len(), 1);
        read.appearance = crate::theme::Appearance::Dark; // the person picked Evening here
        let mut out = serde_json::to_value(&read).unwrap();
        restore(&mut out, &kept);
        assert_eq!(out["appearance"], "Dark");
    }

    #[test]
    fn a_file_that_is_not_json_still_fails() {
        assert!(read::<Persist>("{ not json").is_err());
        assert!(read::<Persist>("[]").is_err());
    }
}
