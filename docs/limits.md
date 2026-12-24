# Memory bound of `parse`

How much heap `parse` can ask for under `Limits`, derived from `crates/jsoncore/src/parse.rs`. Row
`limit_hostile_alloc` of `ROADMAP.md` accepts this derivation with partial tests (decided 2026-12-23); the peak is not
measured.

## The bound

Let `L` be the input length, which is at most `max_input_bytes`. On a 64-bit target the heap bytes requested and
live at any one time are below

    128 * L + 512 * max_depth

and the value `parse` returns holds at most `64 * L` bytes. With the default limits (`L` up to 1 MiB, depth 64) that
is a peak below 128 MiB and a returned value of at most 64 MiB.

The multiple is of the input, not of the other limits. `max_nodes` times `max_string_bytes` is about 1 TiB by
default, but it cannot be approached: a decoded string is never longer than its source text.

"Requested" excludes the allocator's own headers and rounding, the input slice (the caller's), and the call stack
(recursion is bounded by `max_depth`). The bound rests on how the standard library grows `Vec`, `String` and
`HashMap`, which it does not promise; the tests in `crates/jsoncore/tests/limits.rs` notice a change in the first
two, not in the third.

## Sizes and growth

| Item | Bytes on a 64-bit target |
|---|---|
| `Value`, one array slot | 32 |
| `(String, Value)`, one object slot | 56 |
| Index bucket `(String, usize)` plus its control byte | 33 |

A `Vec` pushed to one item at a time has room for 4 slots after the first push, then doubles. So a container with
`n` children has at most `max(4, 2n)` slots, and an empty one allocates nothing. A `String` starts at 8 bytes or
more and doubles, so its capacity is at most `max(8, 2 * length)`.

## The returned value: at most 64 bytes per input byte

Charge each allocation to input bytes that no other allocation is charged to.

| Allocation | Input it is charged to | Heap per input byte, at most |
|---|---|---|
| Array of 1 child (4 slots, 128 bytes) | `[` and `]` | 64 |
| Array of `n` children (at most `64n` bytes) | brackets and `n - 1` commas | below 64 |
| Object of 1 member (4 slots, 224 bytes) | braces, the name's quotes, `:` | 44.8 |
| Object of `n` members (at most `112n` bytes) | braces, quotes, colons, commas (`4n + 1`) | below 28 |
| Name of `s` bytes (at most `max(8, 2s)`) | the `s` bytes between its quotes | 8 |
| String value of `s` bytes (at most `max(8, 2s)`) | its quotes and contents (`s + 2`) | 8/3 |

Numbers, literals, empty strings and empty containers allocate nothing beyond their slot in the parent.

## Transient memory on top

| Source | When | At most |
|---|---|---|
| Growth of one `Vec` or `String`: old and new buffer both live | during a push | `32 * L` |
| Name index: cloned names | objects still open with 10 or more names | `L` |
| Name index: tables, up to 16/7 buckets (about 76 bytes) per member of 5 or more input bytes | the same | `16 * L` |
| Name index: old table during a resize | during an insert | `8 * L` |
| Work stack of the iterative `Drop` for `Value`, holding non-empty containers of 3 or more input bytes each | a failed parse, or a discarded duplicate | `22 * L` |

`64 + 32 + 1 + 16 + 8 = 121`, hence 128. The `Drop` stack is not live at the same time as a growth. The
`512 * max_depth` term covers the open containers of truncated input, whose closing bytes are not there to be charged.

## By limit

| Limit | What it caps | Worst case at the default |
|---|---|---|
| `max_input_bytes` | everything above; the one limit that gives a useful total | peak below 128 MiB |
| `max_depth` | open containers, and so live name indexes; recursion | 64 levels |
| `max_string_bytes` | one string: capacity at most `max(8, 2 * limit)` | 2 MiB |
| `max_array_len` | one array buffer: `32 * next_power_of_two(limit)` | 2 MiB |
| `max_object_len` | one object: `56 * next_power_of_two(limit)` plus `33 * next_power_of_two(limit * 8 / 7)` of index plus names | 3.5 MiB + 4.1 MiB + names |
| `max_nodes` | container slots: at most `224 * limit` in all (`128 * limit` without objects) | 224 MiB, not reached within 1 MiB of input |
| `max_number_len` | nothing: numbers are converted from the input slice; never above 4096 | 0 |

A caller who needs a smaller footprint lowers `max_input_bytes`; lowering `max_nodes` also helps, at about 224
bytes a node in the worst case plus string bytes.

## The worst input found

An array of 8191 copies of `0` wrapped in 63 arrays, under the default limits: 1,048,449 bytes, 524,225 nodes. The
returned value holds 66,314,368 bytes, 63.2 times the input. `row_limit_hostile_alloc`
builds it and counts the capacities.

## Depth ceiling and re-encoded size

The parser treats any `max_depth` above 512 as 512, because it recurses. Output can be longer than its input (`1E15` is
written `1000000000000000.0`, a raw U+2028 as six bytes), so re-parsing encoded output under the same limits can be
refused with `Limit(Input)` or `Limit(NumberLen)`.

The parser likewise treats any `max_number_len` above 4096 as 4096: std's float parser was seen to return wrong values
for lexemes of hundreds of kilobytes (`0.`, 700,000 zeros, `1e700001` is 1.0).

## Not covered

- `encode`, and `Clone` of a returned value, which costs up to the returned value's size again.
- A measured peak. A counting global allocator needs `unsafe impl GlobalAlloc`, and the workspace forbids `unsafe`
  in tests as well.
- 32-bit targets, where the sizes above are smaller but have not been worked through.
