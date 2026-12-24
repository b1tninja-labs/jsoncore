# Divergences from the seeds

Source line numbers are those seen at review time (2026-12-23); later changes to `parse.rs` and `value.rs` moved them.

Written 2026-12-23 for row `reuse_review`. `jsoncore` was read against its two seeds, which this project does not change:

- **berkit**: `berkit/crates/berkit/tests/common/json.rs`, a test-only parser (cited as `berkit:LINE`). It is also
  compiled into the library's differential test (`berkit/crates/berkit/src/tlv/differential.rs:35-36`).
- **tlskit**: `tlskit/tlskit-cli/src/json.rs`, an encoder only (cited as `tlskit:LINE`).

Other citations are `jsoncore` files: `parse.rs`, `encode.rs`, `value.rs`, `options.rs` and `error.rs` are under
`crates/jsoncore/src/`, as they stood in the working tree over commit `1a49654` on 2026-12-23, including the then
uncommitted iterative `Drop` in `value.rs` and `encode.rs`. Parser results and the single escaping difference were also observed by
compiling both seeds beside `jsoncore` in a scratch crate outside the repository.

Verdicts:

- **deliberate**: `PLAN.md`, or where said a `ROADMAP.md` row or a test, chooses the `jsoncore` behaviour.
- **unstated**: the behaviour follows from the design, but no document chooses it.
- **gap**: looks like something `jsoncore` is missing or gets wrong.

## Summary

No parser divergence looks like a gap: wherever `jsoncore` refuses what `berkit` accepts, a document chooses it. Two
items need a decision or an edit:

1. **U+007F** is written raw by `jsoncore` and as `\u007f` by tlskit (E1). The `encode_escape` row and its test choose
   raw, but `PLAN.md:10` says the tlskit escaping rule "is the one kept here".
2. **No value constructors** corresponding to tlskit's `str`, `opt_str` and `obj` (E8). Ergonomics only.

## Parser (against berkit)

| # | Behaviour | berkit | jsoncore | Verdict |
|---|---|---|---|---|
| P1 | Input type | `&str`, so UTF-8 is the caller's job (`berkit:84`); the check at `berkit:236` sees only what came from a `str` | `&[u8]`; bad UTF-8 is `InvalidUtf8` at the first bad byte (`parse.rs:18`, `parse.rs:240-247`) | deliberate: `PLAN.md:31`, `PLAN.md:44` |
| P2 | Byte order mark | Refused only as an "unexpected character" at 0 (`berkit:141`) | Its own kind, `ByteOrderMark` (`parse.rs:28-30`) | deliberate: `PLAN.md:45` |
| P3 | Number grammar | Takes any run of `- + . e E` and digits, then checks only that a digit follows the leading minus signs (`berkit:155-168`). Accepts `01`, `-01`, `--1`, `1.`, `1.e3`, `1e`, `1+2`, `1..2`, `2-1` | RFC 8259 grammar (`parse.rs:341-376`); those are `BadNumber`, except `1+2` and `2-1`, which are `TrailingContent` | deliberate: `PLAN.md:20-21`, row `grammar_values` |
| P4 | Number representation | Source text kept (`berkit:17-18`, `berkit:168`), so `1.50` stays `1.50` | Typed `I64`, `U64` or `F64` (`value.rs:6-13`, `parse.rs:384-397`); the spelling is lost | deliberate: `PLAN.md:29-30` |
| P5 | Integers beyond `i64`/`u64` | Kept as text; `as_u64` is `None` (`berkit:75-80`) | `IntegerRange`, or a lossy `F64` on request; the digits cannot be recovered (`parse.rs:398-401`) | deliberate: `PLAN.md:46`, `PLAN.md:71` |
| P6 | Float overflow | `1e400` accepted as text | `FloatRange` (`parse.rs:404-409`) | deliberate: `PLAN.md:48` |
| P7 | `-0` | The text `-0` | `F64(-0.0)` (`parse.rs:387-389`) | deliberate: `PLAN.md:47` |
| P8 | Number length | No limit | `max_number_len`, default 64 bytes (`parse.rs:378-380`, `options.rs:31`) | deliberate: `docs/policy.md`, "Float overflow to infinity". `PLAN.md:33` omits this limit from its list |
| P9 | Duplicate names | All members kept; `get` returns the first (`berkit:39-43`, `berkit:278`) | `Reject` by default, `FirstWins` or `LastWins` on request; no mode keeps all (`parse.rs:178-197`, `options.rs:36-46`) | deliberate: `PLAN.md:28`, `PLAN.md:42` |
| P10 | Depth | Fixed at 200 containers (`berkit:105-106`, `berkit:146-149`) | `max_depth`, default 64, caller may change it (`parse.rs:119-125`, `options.rs:26`). Documents 65 to 200 deep need the option raised | deliberate: `PLAN.md:58` |
| P11 | Size limits | None on input, string, array, object or value count | All bounded by default (`options.rs:22-33`); input over 1 MiB or an array over 65,536 elements is refused | deliberate: `PLAN.md:33-34`, `PLAN.md:55-56` |
| P12 | Error detail | `offset` and a fixed English reason that names what was expected (`berkit:25-29`, `berkit:256`, `berkit:270`, `berkit:286`) | `ErrorKind`, offset, line, column (`error.rs:58-68`); "expected a key", "expected `:`" and "expected `,`" are all `UnexpectedByte` | shape deliberate: `PLAN.md:36`; losing the expectation is unstated |
| P13 | Error offsets | Often after the offending bytes: unknown escape, control character, surrogate errors (`berkit:194`, `berkit:201`, `berkit:212-227`); a bad literal points at its start (`berkit:137-141`) | Points at the offending byte or the escape's backslash (`parse.rs:109-117`, `parse.rs:257`, `parse.rs:281`, `parse.rs:294-305`). `tru` is `UnexpectedEnd` at 3, not an error at 0 | unstated; `jsoncore` is the more precise |
| P14 | Standard library | Built to compile inside a `no_std` crate (`berkit:7-10`) | Needs `std` (`parse.rs:6` uses `HashMap`), so it cannot replace the reader inside a `no_std` build | deliberate: `PLAN.md:25`, `PLAN.md:71` |
| P15 | Equality | `Json` is `Eq` (`berkit:13`) | `Value` is `PartialEq` only (`value.rs:40`), since it holds `f64` | unstated; follows from P4 |

### Same behaviour

Whitespace is the four RFC bytes (`berkit:117`, `parse.rs:79`). Trailing content, empty input, trailing commas and
non-string names are refused. Raw U+0000 to U+001F is refused and raw U+007F accepted. The escape set is the same, hex
digits of either case are read, surrogate pairs combine, and lone or mismatched surrogates are refused (`berkit:211-226`,
`parse.rs:289-315`), though `berkit` reports a lone low surrogate only as "bad code point". Object order is kept. Every
`berkit` accessor (`get`, `as_str`, `as_bool`, `as_array`, `as_object`, `as_u64`) exists on `Value` (`value.rs:85-161`).

## Encoder (against tlskit)

| # | Behaviour | tlskit | jsoncore | Verdict |
|---|---|---|---|---|
| E1 | U+007F | Written `\u007f` (`tlskit:102-103`), and pinned by `tlskit-cli/tests/audit.rs:271` and `tlskit-cli/tests/formats.rs:121` | Written raw (`encode.rs:168-177`), pinned by `row_encode_escape` in `crates/jsoncore/tests/encode.rs` | deliberate by row `encode_escape` ("everything else is written as UTF-8"), but contradicts `PLAN.md:10`. Both forms are valid RFC 8259. A tlskit migration would change its output and fail those two tests |
| E2 | Numbers | `UInt(u64)` only (`tlskit:12-13`, `tlskit:58-60`) | `I64`, `U64`, `F64` (`encode.rs:124-147`); a non-negative `u64` prints the same digits | deliberate: `PLAN.md:29-30` |
| E3 | Failure | Infallible (`tlskit:48-52`) | `Result`: `NonFinite` or `Limit(Depth)` (`encode.rs:37`, `encode.rs:108-114`, `encode.rs:129-131`) | deliberate: `PLAN.md:35`, rows `encode_numbers`, `encode_limits` |
| E4 | Depth | Unlimited recursion (`tlskit:54-85`) | Iterative writer, refuses more than `max_depth` containers, default 64 (`encode.rs:37-105`, `options.rs:85`). A parser limit raised above 64 does not raise this one | deliberate: `PLAN.md:35`, row `encode_limits` |
| E5 | Output type | `String` (`tlskit:48`) | `Vec<u8>` (`encode.rs:37`) | deliberate: `PLAN.md:35` |
| E6 | Layout | Compact only (`tlskit:46-52`) | Compact by default; `indent` optional (`options.rs:70-87`, `encode.rs:116-122`) | deliberate (addition): `PLAN.md:35`, row `encode_sorted` |
| E7 | Member order | Kept (`tlskit:72-83`) | Kept by default; `sort_keys` optional (`encode.rs:60-64`) | deliberate (addition): `PLAN.md:35` |
| E8 | Building values | `Json::str`, `Json::opt_str`, `Json::obj` with `&str` names (`tlskit:22-44`) | None; callers write `Value::String(..to_owned())` and own every name (`value.rs:40-54`) | gap (ergonomics) or unstated: neither `PLAN.md` nor `ROADMAP.md` mentions it |

### Same behaviour

With default options the escaping of `"`, `\`, `\b \f \n \r \t`, the other controls below U+0020 (lowercase `\u00xx`),
U+2028 and U+2029 is identical, names are escaped like values, and `/` and all other characters are raw. Comparing every
character below U+2100 one at a time found U+007F as the only difference. Neither encoder checks for duplicate names, so
either can write a hand-built object that the default `jsoncore` parser refuses.

## The value type (against both)

| # | Behaviour | Seeds | jsoncore | Verdict |
|---|---|---|---|---|
| V1 | Moving contents out | Neither type implements `Drop` (`berkit:13-22`, `tlskit:6-20`), so an owned value can be destructured | `Value` implements `Drop` (`value.rs:56-66`), so `match v { Value::String(s) => s, .. }` on an owned value does not compile; use `std::mem::take` (`value.rs:27-39`) | deliberate: `PLAN.md:58-59`, row `encode_limits` |

## Noticed on the way

Fixed 2026-12-23 (the object-length check now precedes the value). As first noticed: `parse.rs:3-4` says every limit is
checked before the allocation it guards. For `max_object_len` the value of the first excess member is parsed, and so
allocated, before the refusal (`parse.rs:182` precedes `parse.rs:190-192`). Arrays check first (`parse.rs:137-140`).
Row `limit_hostile_alloc` was closed on the derived bound in `docs/limits.md`.
