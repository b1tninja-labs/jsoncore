# jsoncore

Strict, bounded, dependency-free RFC 8259 JSON codec

The choices RFC 8259 leaves open (duplicate keys, byte order mark, number range and so on) are listed in [docs/policy.md](https://github.com/b1tninja-labs/jsoncore/blob/main/docs/policy.md); [ROADMAP.md](https://github.com/b1tninja-labs/jsoncore/blob/main/ROADMAP.md) has the obligations.

## Use

```toml
[dependencies]
jsoncore = "0.1"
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

Minimum supported Rust version: 1.85 (see [docs/msrv.md](https://github.com/b1tninja-labs/jsoncore/blob/main/docs/msrv.md)). Contributing: [CONTRIBUTING.md](https://github.com/b1tninja-labs/jsoncore/blob/main/CONTRIBUTING.md).
