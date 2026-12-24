# jsoncore

Strict, bounded, dependency-free RFC 8259 JSON codec

Status: the parser and encoder are implemented; the crate is not published (`publish = false`, publishing is the owner's call). See `ROADMAP.md` for the obligations and `docs/policy.md` for the choices RFC 8259 leaves open.

## Use

Depend on it by path or by git:

```toml
[dependencies]
jsoncore = { git = "https://github.com/b1tninja-labs/jsoncore.git" }
# or, from a sibling checkout:
# jsoncore = { path = "../jsoncore/crates/jsoncore" }
```

`parse` takes bytes and `encode` returns them; both are bounded by the options passed in:

```rust
use jsoncore::{EncodeOptions, Error, Options, Value, encode, parse};

fn main() -> Result<(), Error> {
    let input = br#"{"name":"jsoncore","ids":[1,2]}"#;
    let value = parse(input, &Options::default())?;
    assert_eq!(value.get("name").and_then(Value::as_str), Some("jsoncore"));
    assert_eq!(encode(&value, &EncodeOptions::default())?, input);
    Ok(())
}
```

## Develop

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo doc --no-deps

Minimum supported Rust version: 1.85 (see `docs/msrv.md`). Contributing: `CONTRIBUTING.md`.
