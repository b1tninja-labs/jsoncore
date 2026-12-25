//! The `value` group of `ROADMAP.md`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use jsoncore::{Number, Value};

#[test]
fn row_value_model() {
    let obj = Value::Object(vec![
        ("a".into(), Value::Number(Number::I64(-5))),
        ("a".into(), Value::Number(Number::U64(u64::MAX))),
        ("s".into(), Value::String("x".into())),
        ("b".into(), Value::Bool(true)),
        (
            "l".into(),
            Value::Array(vec![Value::Null, Value::Number(Number::F64(1.5))]),
        ),
    ]);
    // Object keeps order; get returns the first match; lookup of an absent name is None.
    assert_eq!(obj.as_object().map(<[_]>::len), Some(5));
    assert_eq!(obj.get("a").and_then(Value::as_i64), Some(-5));
    assert_eq!(obj.get("missing"), None);
    assert_eq!(obj.get("s").and_then(Value::as_str), Some("x"));
    assert_eq!(obj.get("b").and_then(Value::as_bool), Some(true));
    let list = obj.get("l").and_then(Value::as_array);
    assert_eq!(list.map(<[_]>::len), Some(2));
    assert_eq!(
        list.and_then(|l| l.get(1)).and_then(Value::as_f64),
        Some(1.5)
    );

    // Accessors on the wrong variant return None and never panic.
    for v in [
        Value::Null,
        Value::Bool(false),
        Value::String("s".into()),
        Value::Array(vec![]),
        Value::Object(vec![]),
        Value::Number(Number::F64(2.0)),
    ] {
        assert_eq!(Value::Null.get("k"), None);
        assert!(v.as_i64().is_none() && v.as_u64().is_none());
        if !matches!(v, Value::Number(_)) {
            assert!(v.as_f64().is_none());
        }
        if !matches!(v, Value::String(_)) {
            assert!(v.as_str().is_none());
        }
        if !matches!(v, Value::Bool(_)) {
            assert!(v.as_bool().is_none());
        }
        if !matches!(v, Value::Array(_)) {
            assert!(v.as_array().is_none());
        }
        if !matches!(v, Value::Object(_)) {
            assert!(v.as_object().is_none());
        }
    }

    // Integer accessors: sign and range.
    assert_eq!(Value::Number(Number::I64(7)).as_u64(), Some(7));
    assert_eq!(Value::Number(Number::I64(-1)).as_u64(), None);
    assert_eq!(
        Value::Number(Number::U64(u64::MAX)).as_u64(),
        Some(u64::MAX)
    );
    assert_eq!(Value::Number(Number::U64(u64::MAX)).as_i64(), None);
    assert_eq!(Value::Number(Number::I64(3)).as_f64(), Some(3.0));
    // Typing is canonical: the same integer in different variants is not equal.
    assert_ne!(
        Value::Number(Number::I64(1)),
        Value::Number(Number::F64(1.0))
    );
}

/// `Value` as the compiler would implement it: the oracle for the hand-written `Clone`, `PartialEq` and `Debug`.
#[derive(Clone, Debug, PartialEq)]
enum Mirror {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Mirror>),
    Object(Vec<(String, Mirror)>),
}

/// Recursive, so for shallow values only.
fn mirror(value: &Value) -> Mirror {
    match value {
        Value::Null => Mirror::Null,
        Value::Bool(b) => Mirror::Bool(*b),
        Value::Number(n) => Mirror::Number(*n),
        Value::String(s) => Mirror::String(s.clone()),
        Value::Array(a) => Mirror::Array(a.iter().map(mirror).collect()),
        Value::Object(m) => Mirror::Object(m.iter().map(|(k, v)| (k.clone(), mirror(v))).collect()),
    }
}

/// A repeatable pseudo-random tree (xorshift). Leaves and keys come from small sets, so that equal pairs occur.
fn tree(seed: &mut u64, room: u32) -> Value {
    fn next(seed: &mut u64, n: u64) -> usize {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        seed.checked_rem(n)
            .and_then(|r| usize::try_from(r).ok())
            .expect("small")
    }
    let kinds = if room == 0 { 4 } else { 6 };
    match next(seed, kinds) {
        0 => Value::Null,
        1 => Value::Bool(next(seed, 2) == 0),
        2 => Value::Number(Number::I64([0, 1][next(seed, 2)])),
        3 => Value::String(["", "a"][next(seed, 2)].into()),
        4 => Value::Array(
            (0..next(seed, 4))
                .map(|_| tree(seed, room.saturating_sub(1)))
                .collect(),
        ),
        _ => Value::Object(
            (0..next(seed, 4))
                .map(|_| {
                    let key = ["k", "l"][next(seed, 2)];
                    (key.into(), tree(seed, room.saturating_sub(1)))
                })
                .collect(),
        ),
    }
}

/// Every variant, the awkward scalars, empty and nested containers, and random trees.
fn samples() -> Vec<Value> {
    let mut all = vec![Value::Null, Value::Bool(true), Value::Bool(false)];
    all.extend([i64::MIN, -1, 0, 1].map(|n| Value::Number(Number::I64(n))));
    all.extend([1, u64::MAX].map(|n| Value::Number(Number::U64(n))));
    let floats = [
        0.0,
        -0.0,
        1.0,
        1.5,
        1e300,
        1e-300,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    all.extend(floats.map(|f| Value::Number(Number::F64(f))));
    all.extend(["", "a", "q\"\\\n\t\u{0}\u{7f}\u{2028}é😀"].map(|s| Value::String(s.into())));
    all.push(Value::Array(vec![]));
    all.push(Value::Object(vec![]));
    let scalars = all.clone();
    all.push(Value::Array(scalars.clone()));
    all.push(Value::Object(
        scalars
            .iter()
            .map(|v| ("k\n\"".to_string(), v.clone()))
            .collect(),
    ));
    for f in [f64::NAN, 0.0, -0.0] {
        let number = Value::Number(Number::F64(f));
        all.push(Value::Array(vec![number.clone()]));
        all.push(Value::Object(vec![("a".into(), number)]));
    }
    // Same shape, one difference: length, key, order.
    let member = |k: &str| (k.to_string(), Value::Null);
    all.push(Value::Array(vec![Value::Null]));
    all.push(Value::Array(vec![Value::Null, Value::Null]));
    all.push(Value::Object(vec![member("a")]));
    all.push(Value::Object(vec![member("b")]));
    all.push(Value::Object(vec![member("a"), member("b")]));
    all.push(Value::Object(vec![member("b"), member("a")]));
    let mut seed = 0x9e37_79b9_7f4a_7c15;
    all.extend((0..300).map(|_| tree(&mut seed, 4)));
    all
}

#[test]
fn clone_matches_derived() {
    for v in samples() {
        // Compared as text, which tells -0.0 from 0.0 and holds for NaN.
        assert_eq!(
            format!("{:?}", mirror(&v.clone())),
            format!("{:?}", mirror(&v))
        );
        let mut target = Value::String("old".into());
        target.clone_from(&v);
        assert_eq!(
            format!("{:?}", mirror(&target)),
            format!("{:?}", mirror(&v))
        );
    }
}

#[test]
fn eq_matches_derived() {
    let all = samples();
    for a in &all {
        for b in &all {
            assert_eq!(a == b, mirror(a) == mirror(b), "{a:?} == {b:?}");
            assert_eq!(a != b, mirror(a) != mirror(b), "{a:?} != {b:?}");
        }
    }
}

#[test]
fn debug_matches_derived() {
    for v in samples() {
        let m = mirror(&v);
        assert_eq!(format!("{v:?}"), format!("{m:?}"));
        assert_eq!(format!("{v:#?}"), format!("{m:#?}"));
        // Format parameters reach the scalars just as they do through the derive.
        assert_eq!(format!("{v:x?}"), format!("{m:x?}"));
        assert_eq!(format!("{v:#X?}"), format!("{m:#X?}"));
        assert_eq!(format!("{v:+08.2?}"), format!("{m:+08.2?}"));
        assert_eq!(format!("{v:#9.1?}"), format!("{m:#9.1?}"));
    }
}

/// Runs `test` on a thread with a 2 MiB stack.
fn on_small_stack(test: fn()) {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(test)
        .expect("spawn")
        .join()
        .expect("join");
}

const DEEP: usize = 1_000_000;

/// `leaf` inside `depth` containers, alternately an array and an object.
fn nested(depth: usize, leaf: Value) -> Value {
    (0..depth).fold(leaf, |inner, i| {
        if i % 2 == 0 {
            Value::Array(vec![inner])
        } else {
            Value::Object(vec![("k".into(), inner)])
        }
    })
}

/// The `{:?}` text of `nested(depth, Value::Null)`.
fn nested_debug(depth: usize) -> String {
    let mut text = String::new();
    for i in (0..depth).rev() {
        text.push_str(if i % 2 == 0 {
            "Array(["
        } else {
            "Object([(\"k\", "
        });
    }
    text.push_str("Null");
    for i in 0..depth {
        text.push_str(if i % 2 == 0 { "])" } else { ")])" });
    }
    text
}

#[test]
fn deep_clone() {
    on_small_stack(|| {
        let value = nested(DEEP, Value::Bool(true));
        let copy = value.clone();
        let mut at = &copy;
        let mut depth = 0;
        loop {
            at = match at {
                Value::Array(a) if a.len() == 1 => &a[0],
                Value::Object(m) if m.len() == 1 && m[0].0 == "k" => &m[0].1,
                _ => break,
            };
            depth += 1;
        }
        assert_eq!(depth, DEEP);
        assert_eq!(at.as_bool(), Some(true));
    });
}

#[test]
fn deep_eq() {
    on_small_stack(|| {
        // Compared into locals, so that a failure does not print the values.
        let value = nested(DEEP, Value::Null);
        let same = value == nested(DEEP, Value::Null);
        let other_leaf = value == nested(DEEP, Value::Bool(false));
        let other_depth = value == nested(DEEP - 1, Value::Null);
        let nan = nested(DEEP, Value::Number(Number::F64(f64::NAN)));
        let alias = &nan;
        let reflexive = nan == *alias;
        assert!(same);
        assert!(!other_leaf && !other_depth && !reflexive);
    });
}

#[test]
fn deep_debug() {
    on_small_stack(|| {
        let text = format!("{:?}", nested(DEEP, Value::Null));
        let same = text == nested_debug(DEEP);
        assert!(same);
    });
}

/// Pretty output grows with the square of the depth (terabytes at 1,000,000), so this goes 5,000 deep, which is
/// already far past what a recursive formatter manages on this stack, and only counts the bytes.
#[test]
fn deep_debug_pretty() {
    struct Count(usize);
    impl std::fmt::Write for Count {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0 += s.len();
            Ok(())
        }
    }
    on_small_stack(|| {
        use std::fmt::Write;
        let mut count = Count(0);
        write!(count, "{:#?}", nested(5_000, Value::Null)).expect("format");
        assert!(count.0 > 100_000_000, "{}", count.0);
    });
}

#[test]
fn debug_stops_at_the_first_writer_error() {
    /// Accepts `left` writes, then fails; counts the writes tried after that.
    struct Budget {
        left: usize,
        after: usize,
    }
    impl std::fmt::Write for Budget {
        fn write_str(&mut self, _: &str) -> std::fmt::Result {
            if self.left == 0 {
                self.after += 1;
                return Err(std::fmt::Error);
            }
            self.left -= 1;
            Ok(())
        }
    }
    let value = Value::Object(vec![(
        "k".to_string(),
        Value::Array(vec![Value::Null, Value::Bool(true)]),
    )]);
    for left in 0..10 {
        for pretty in [false, true] {
            let mut out = Budget { left, after: 0 };
            let result = if pretty {
                std::fmt::write(&mut out, format_args!("{value:#?}"))
            } else {
                std::fmt::write(&mut out, format_args!("{value:?}"))
            };
            assert!(result.is_err(), "{left} {pretty}");
            assert_eq!(out.after, 1, "{left} {pretty}");
        }
    }
}

#[test]
fn clone_builds_each_container_at_its_final_length() {
    let mut array = Vec::with_capacity(16);
    array.push(Value::Null);
    let mut members = Vec::with_capacity(16);
    members.push(("a".to_string(), Value::Array(array)));
    let copy = Value::Object(members).clone();
    let Value::Object(members) = &copy else {
        panic!("object");
    };
    assert_eq!(members.capacity(), members.len());
    let Some((_, Value::Array(array))) = members.first() else {
        panic!("array");
    };
    assert_eq!(array.capacity(), array.len());
}
