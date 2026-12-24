//! Tests for the `limits` group of `ROADMAP.md`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use jsoncore::{DuplicateKeys, ErrorKind, LimitKind, Limits, Options, Value, parse};

fn with(limits: Limits) -> Options {
    Options {
        limits,
        ..Options::default()
    }
}

#[test]
fn row_limit_input() {
    let opts = with(Limits {
        max_input_bytes: 4,
        ..Limits::default()
    });
    assert!(parse(b"[1,2", &opts).is_err());
    // Over the limit is refused before the first byte is read, even for garbage.
    let e = parse(b"\xFF\xFF\xFF\xFF\xFF", &opts).expect_err("limit");
    assert_eq!((e.kind, e.offset), (ErrorKind::Limit(LimitKind::Input), 0));
    let e = parse(b"[1,2]", &opts).expect_err("limit");
    assert_eq!(e.kind, ErrorKind::Limit(LimitKind::Input));
    assert_eq!(
        parse(b"[12]", &opts)
            .unwrap()
            .as_array()
            .map(<[Value]>::len),
        Some(1)
    );
    // A zero limit refuses even the empty input with the limit kind only when non-empty.
    let zero = with(Limits {
        max_input_bytes: 0,
        ..Limits::default()
    });
    assert_eq!(
        parse(b"1", &zero).expect_err("limit").kind,
        ErrorKind::Limit(LimitKind::Input)
    );
}

#[test]
fn row_limit_depth() {
    let at = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    let default = Options::default();
    assert!(parse(at(64).as_bytes(), &default).is_ok());
    let e = parse(at(65).as_bytes(), &default).expect_err("depth");
    assert_eq!((e.kind, e.offset), (ErrorKind::Limit(LimitKind::Depth), 64));
    // Objects count too.
    let mut obj = String::new();
    for _ in 0..65 {
        obj.push_str("{\"a\":");
    }
    obj.push('1');
    obj.push_str(&"}".repeat(65));
    assert_eq!(
        parse(obj.as_bytes(), &default).expect_err("depth").kind,
        ErrorKind::Limit(LimitKind::Depth)
    );
    // Depth zero admits scalars only.
    let flat = with(Limits {
        max_depth: 0,
        ..Limits::default()
    });
    assert!(parse(b"1", &flat).is_ok());
    assert!(parse(b"[]", &flat).is_err());
    // A million nested arrays on a 2 MiB stack: an error, not an overflow.
    let result = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let input = vec![b'['; 1_000_000];
            let opts = Options {
                limits: Limits {
                    max_input_bytes: 2_000_000,
                    ..Limits::default()
                },
                ..Options::default()
            };
            parse(&input, &opts).map(|_| ())
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        result.expect_err("depth").kind,
        ErrorKind::Limit(LimitKind::Depth)
    );
    // The same with a raised depth limit that the stack can still honour.
    let result = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let input = vec![b'['; 1_000_000];
            let opts = Options {
                limits: Limits {
                    max_input_bytes: 2_000_000,
                    max_depth: 1_000,
                    ..Limits::default()
                },
                ..Options::default()
            };
            parse(&input, &opts).map(|_| ())
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        result.expect_err("depth").kind,
        ErrorKind::Limit(LimitKind::Depth)
    );
}

#[test]
fn row_limit_string() {
    let opts = with(Limits {
        max_string_bytes: 4,
        ..Limits::default()
    });
    assert!(parse(b"\"abcd\"", &opts).is_ok());
    let e = parse(b"\"abcde\"", &opts).expect_err("limit");
    assert_eq!((e.kind, e.offset), (ErrorKind::Limit(LimitKind::String), 1));
    // Decoded bytes count, not source bytes: \u00e9 is two bytes.
    assert!(parse(br#""\u00e9\u00e9""#, &opts).is_ok());
    assert_eq!(
        parse(br#""\u00e9\u00e9x""#, &opts).expect_err("limit").kind,
        ErrorKind::Limit(LimitKind::String)
    );
    // An astral escape pair is four bytes.
    assert!(parse(br#""\uD83D\uDE00""#, &opts).is_ok());
    assert_eq!(
        parse(br#""a\uD83D\uDE00""#, &opts).expect_err("limit").kind,
        ErrorKind::Limit(LimitKind::String)
    );
    // Names are limited alike.
    assert_eq!(
        parse(br#"{"abcde":1}"#, &opts).expect_err("limit").kind,
        ErrorKind::Limit(LimitKind::String)
    );
    // An unterminated huge string stops at the limit rather than at the end of the input.
    let big = format!("\"{}", "x".repeat(10_000));
    let e = parse(big.as_bytes(), &opts).expect_err("limit");
    assert_eq!(e.kind, ErrorKind::Limit(LimitKind::String));
}

#[test]
fn row_limit_entries() {
    let arrays = with(Limits {
        max_array_len: 3,
        ..Limits::default()
    });
    assert!(parse(b"[1,1,1]", &arrays).is_ok());
    let e = parse(b"[1,1,1,1]", &arrays).expect_err("limit");
    assert_eq!(
        (e.kind, e.offset),
        (ErrorKind::Limit(LimitKind::ArrayLen), 7)
    );
    // A flood stops at the limit, not at the end of the input.
    let flood = format!("[{}", "1,".repeat(100_000));
    let e = parse(flood.as_bytes(), &arrays).expect_err("limit");
    assert_eq!(e.kind, ErrorKind::Limit(LimitKind::ArrayLen));
    assert!(e.offset < 10);
    let objects = with(Limits {
        max_object_len: 2,
        ..Limits::default()
    });
    assert!(parse(br#"{"a":1,"b":2}"#, &objects).is_ok());
    assert_eq!(
        parse(br#"{"a":1,"b":2,"c":3}"#, &objects)
            .expect_err("limit")
            .kind,
        ErrorKind::Limit(LimitKind::ObjectLen)
    );
    // Nodes bound the whole document: every value counts, including containers.
    let nodes = with(Limits {
        max_nodes: 4,
        ..Limits::default()
    });
    assert!(parse(b"[1,2,3]", &nodes).is_ok());
    let e = parse(b"[1,2,3,4]", &nodes).expect_err("limit");
    assert_eq!(e.kind, ErrorKind::Limit(LimitKind::Nodes));
    assert_eq!(
        parse(b"[[1],[2],[3]]", &nodes).expect_err("limit").kind,
        ErrorKind::Limit(LimitKind::Nodes)
    );
    // Many small arrays do not slip past the per-array limit.
    assert_eq!(
        parse(b"[[1,2],[1,2],[1,2],[1,2]]", &nodes)
            .expect_err("limit")
            .kind,
        ErrorKind::Limit(LimitKind::Nodes)
    );
}

// Row `limit_hostile_alloc`, see `docs/limits.md`. A counting global allocator needs `unsafe`, so these tests
// measure what can be seen safely: the capacities held by the returned value. Transient memory is not measured.

/// Heap bytes held by `v`, from the capacity of every `String` and `Vec` in it.
fn retained(v: &Value) -> usize {
    match v {
        Value::String(s) => s.capacity(),
        Value::Array(a) => {
            a.capacity() * size_of::<Value>() + a.iter().map(retained).sum::<usize>()
        }
        Value::Object(m) => {
            m.capacity() * size_of::<(String, Value)>()
                + m.iter()
                    .map(|(k, v)| k.capacity() + retained(v))
                    .sum::<usize>()
        }
        _ => 0,
    }
}

/// `[item,item,...]` with `count` items.
fn array_of(item: &str, count: usize) -> String {
    format!("[{}]", vec![item; count].join(","))
}

#[cfg(target_pointer_width = "64")]
#[test]
fn slot_sizes_are_the_ones_docs_limits_uses() {
    assert_eq!(size_of::<Value>(), 32);
    assert_eq!(size_of::<(String, Value)>(), 56);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn retained_heap_is_at_most_64_bytes_per_input_byte() {
    let arrays = format!("{}0{}", "[".repeat(63), "]".repeat(63));
    let objects = format!("{}0{}", "{\"\":".repeat(63), "}".repeat(63));
    let names = format!("{}0{}", "{\"k\":".repeat(63), "}".repeat(63));
    let wide: Vec<String> = (0..60_000).map(|i| format!("\"{i}\":[0]")).collect();
    let inputs = [
        array_of(&arrays, 8191),
        array_of(&objects, 3000),
        array_of(&names, 2500),
        array_of("[0]", 65_536),
        array_of("\"a\"", 65_536),
        array_of("{\"a\":\"a\"}", 65_536),
        format!("{{{}}}", wide.join(",")),
    ];
    for input in &inputs {
        let value = parse(input.as_bytes(), &Options::default()).expect("within default limits");
        let held = retained(&value);
        assert!(held <= 64 * input.len(), "{held} for {}", input.len());
    }
    // The worst case named in docs/limits.md: the bound is nearly reached.
    let worst = &inputs[0];
    let value = parse(worst.as_bytes(), &Options::default()).expect("within default limits");
    assert_eq!((worst.len(), retained(&value)), (1_048_449, 66_314_368));
}

#[test]
fn string_capacity_is_at_most_twice_its_length() {
    // A long run followed by one escape makes the string grow by doubling.
    let input = format!("\"{}\\n\"", "a".repeat(600_000));
    let value = parse(input.as_bytes(), &Options::default()).expect("within default limits");
    let held = retained(&value);
    assert!(held > 600_001, "expected spare capacity, got {held}");
    assert!(held <= 2 * 600_001, "{held}");
}

#[test]
fn a_discarded_duplicate_is_not_retained() {
    let big = array_of("[0]", 1000);
    let input = format!("{{\"a\":{big},\"a\":0}}");
    let options = Options {
        duplicate_keys: DuplicateKeys::LastWins,
        ..Options::default()
    };
    let value = parse(input.as_bytes(), &options).expect("within default limits");
    assert!(retained(&value) <= 4 * size_of::<(String, Value)>() + 8);
}

#[test]
fn object_len_is_refused_before_the_value_is_parsed() {
    let opts = with(Limits {
        max_object_len: 0,
        ..Limits::default()
    });
    // The value is malformed, so reaching it shows up as a different error.
    let e = parse(br#"{"a":[1,!]}"#, &opts).expect_err("limit");
    assert_eq!(e.kind, ErrorKind::Limit(LimitKind::ObjectLen));
}

#[test]
#[ignore = "needs a counting global allocator, which needs `unsafe`; owner decision, see docs/limits.md"]
fn row_limit_hostile_alloc() {
    panic!("not built: the peak heap of `parse` is not measured");
}

#[test]
fn a_raised_depth_limit_is_capped_before_the_stack_runs_out() {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(|| {
            let opts = with(Limits {
                max_depth: usize::MAX,
                ..Limits::default()
            });
            let e = parse("{\"a\":".repeat(5000).as_bytes(), &opts).expect_err("limit");
            assert_eq!(e.kind, ErrorKind::Limit(LimitKind::Depth));
        })
        .expect("spawn")
        .join()
        .expect("join");
}
