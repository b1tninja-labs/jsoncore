//! The document model.

use std::fmt::{self, Write};
use std::{iter, mem, slice};

/// A JSON number, canonically typed: `I64` whenever the integer fits, `U64` only above `i64::MAX`, `F64` for
/// anything with a fraction or exponent and for `-0`. `F64` is always finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    /// A signed integer.
    I64(i64),
    /// An unsigned integer above `i64::MAX`.
    U64(u64),
    /// A finite binary64 value.
    F64(f64),
}

/// A JSON value. Objects keep member order.
///
/// # Depth and the call stack
/// A `Value` built by hand can nest without bound ([`crate::Limits`] governs only what [`crate::parse`] builds).
/// Nothing here recurses on the depth of the value: dropping, `clone`, `==`, `Debug` formatting, and
/// [`crate::encode`], which also refuses nesting beyond [`crate::EncodeOptions::max_depth`].
///
/// `clone`, `==` and `Debug` are written by hand to behave as the derived impls would: an `F64` NaN is not equal to
/// itself, `-0.0 == 0.0`, and `{:?}` and `{:#?}` print the same text (except with a newline as the fill character). Pretty output indents by depth, so its length
/// grows with the square of the depth; bound that before formatting a deep value with `{:#?}`.
///
/// # Taking ownership of contents
/// `Value` implements [`Drop`], so its contents cannot be moved out by pattern (`match v { Value::String(s) => s,
/// .. }` on an owned `v` does not compile). Match on `&mut v` and use [`std::mem::take`]:
///
/// ```
/// # use jsoncore::Value;
/// let mut v = Value::String("text".into());
/// let text = match &mut v {
///     Value::String(s) => std::mem::take(s),
///     _ => String::new(),
/// };
/// assert_eq!(text, "text");
/// ```
pub enum Value {
    /// `null`
    Null,
    /// `true` or `false`
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object as ordered members.
    Object(Vec<(String, Value)>),
}

/// Iterative, so that dropping a deep value cannot overflow the call stack. Containers are unlinked onto a heap
/// stack before their parent is freed; a value without nested containers allocates nothing here.
impl Drop for Value {
    fn drop(&mut self) {
        let mut stack = Vec::new();
        unlink_nested(self, &mut stack);
        while let Some(mut value) = stack.pop() {
            unlink_nested(&mut value, &mut stack);
        }
    }
}

/// Moves the non-empty containers directly inside `value` onto `stack`. The other children are dropped here, which
/// goes no deeper: they hold nothing that has a child.
fn unlink_nested(value: &mut Value, stack: &mut Vec<Value>) {
    fn nests(value: &Value) -> bool {
        match value {
            Value::Array(a) => !a.is_empty(),
            Value::Object(m) => !m.is_empty(),
            _ => false,
        }
    }
    match value {
        Value::Array(a) => stack.extend(a.drain(..).filter(nests)),
        Value::Object(m) => stack.extend(m.drain(..).map(|(_, v)| v).filter(nests)),
        _ => {}
    }
}

type Member = (String, Value);

/// One open array or object being copied: the source items still to copy and the copies made so far.
enum Copying<'a> {
    Elements(slice::Iter<'a, Value>, Vec<Value>),
    /// The key is that of the member whose value is being copied.
    Members(slice::Iter<'a, Member>, Vec<Member>, &'a String),
}

/// Iterative, with one entry on the heap stack per open container. Each copy is built at its final length, as the
/// derived impl builds it.
impl Clone for Value {
    fn clone(&self) -> Self {
        let mut open: Vec<Copying<'_>> = Vec::new();
        let mut source = self;
        loop {
            // A container with something in it is opened and its first child is next; anything else is copied whole.
            let mut copy = match source {
                Value::Null => Value::Null,
                Value::Bool(b) => Value::Bool(*b),
                Value::Number(n) => Value::Number(*n),
                Value::String(s) => Value::String(s.clone()),
                Value::Array(a) => {
                    let mut from = a.iter();
                    if let Some(first) = from.next() {
                        open.push(Copying::Elements(from, Vec::with_capacity(a.len())));
                        source = first;
                        continue;
                    }
                    Value::Array(Vec::new())
                }
                Value::Object(m) => {
                    let mut from = m.iter();
                    if let Some((key, first)) = from.next() {
                        open.push(Copying::Members(from, Vec::with_capacity(m.len()), key));
                        source = first;
                        continue;
                    }
                    Value::Object(Vec::new())
                }
            };
            // Put the copy into its container, closing each container that this fills.
            loop {
                let Some(container) = open.last_mut() else {
                    return copy;
                };
                match container {
                    Copying::Elements(from, to) => {
                        to.push(copy);
                        if let Some(next) = from.next() {
                            source = next;
                            break;
                        }
                        copy = Value::Array(mem::take(to));
                    }
                    Copying::Members(from, to, key) => {
                        to.push((key.clone(), copy));
                        if let Some((next_key, next)) = from.next() {
                            *key = next_key;
                            source = next;
                            break;
                        }
                        copy = Value::Object(mem::take(to));
                    }
                }
                open.pop();
            }
        }
    }
}

/// The pairs still to compare inside one open array or object.
enum Pairs<'a> {
    Elements(iter::Zip<slice::Iter<'a, Value>, slice::Iter<'a, Value>>),
    Members(iter::Zip<slice::Iter<'a, Member>, slice::Iter<'a, Member>>),
}

/// Iterative, with one entry on the heap stack per open container. Like the derived impl it goes left to right and
/// stops at the first difference. There is no shortcut for a value compared with itself, because a NaN inside it makes
/// it unequal.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        let mut open: Vec<Pairs<'_>> = Vec::new();
        let mut next = Some((self, other));
        loop {
            if let Some(pair) = next.take() {
                match pair {
                    (Value::Null, Value::Null) => {}
                    (Value::Bool(a), Value::Bool(b)) if a == b => {}
                    (Value::Number(a), Value::Number(b)) if a == b => {}
                    (Value::String(a), Value::String(b)) if a == b => {}
                    (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                        open.push(Pairs::Elements(a.iter().zip(b)));
                    }
                    (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
                        open.push(Pairs::Members(a.iter().zip(b)));
                    }
                    _ => return false,
                }
            }
            match open.last_mut() {
                None => return true,
                Some(Pairs::Elements(pairs)) => next = pairs.next(),
                Some(Pairs::Members(pairs)) => {
                    if let Some(((key_a, a), (key_b, b))) = pairs.next() {
                        if key_a != key_b {
                            return false;
                        }
                        next = Some((a, b));
                    }
                }
            }
            if next.is_none() {
                open.pop();
            }
        }
    }
}

/// Something the derived `Debug` would print.
enum Node<'a> {
    Value(&'a Value),
    Number(&'a Number),
    Elements(&'a [Value]),
    Members(&'a [(String, Value)]),
    Member(&'a (String, Value)),
    /// A primitive, which formats itself without recursion and on one line.
    Scalar(&'a dyn fmt::Debug),
}

/// The items still to print inside one open pair of delimiters.
enum Items<'a> {
    One(Option<Node<'a>>),
    Two(Option<Node<'a>>, Option<Node<'a>>),
    Elements(slice::Iter<'a, Value>),
    Members(slice::Iter<'a, (String, Value)>),
}

impl<'a> Items<'a> {
    fn next(&mut self) -> Option<Node<'a>> {
        match self {
            Items::One(only) => only.take(),
            Items::Two(first, second) => first.take().or_else(|| second.take()),
            Items::Elements(values) => values.next().map(Node::Value),
            Items::Members(members) => members.next().map(Node::Member),
        }
    }
}

struct Group<'a> {
    items: Items<'a>,
    close: char,
    /// Whether an item has been printed, which decides where separators go.
    started: bool,
}

/// In pretty mode, a line break and `depth` levels of indent.
fn line(f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
    f.write_str("\n")?;
    for _ in 0..depth {
        f.write_str("    ")?;
    }
    Ok(())
}

/// Iterative, with one entry on the heap stack per open group, and the same text as the derived impl for `{:?}` and
/// `{:#?}`. Scalars are formatted with the caller's `Formatter`, so flags such as `{:x?}` and `{:.2?}` reach them too.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pretty = f.alternate();
        let mut open: Vec<Group<'_>> = Vec::new();
        let mut next = Some(Node::Value(self));
        loop {
            if let Some(node) = next.take() {
                // Each arm that does not `continue` opens a group.
                let (opening, items, close) = match node {
                    Node::Scalar(scalar) => {
                        scalar.fmt(f)?;
                        continue;
                    }
                    Node::Value(Value::Null) => {
                        f.write_str("Null")?;
                        continue;
                    }
                    Node::Value(Value::Bool(b)) => {
                        ("Bool(", Items::One(Some(Node::Scalar(b))), ')')
                    }
                    Node::Value(Value::Number(n)) => {
                        ("Number(", Items::One(Some(Node::Number(n))), ')')
                    }
                    Node::Value(Value::String(s)) => {
                        ("String(", Items::One(Some(Node::Scalar(s))), ')')
                    }
                    Node::Value(Value::Array(a)) => {
                        ("Array(", Items::One(Some(Node::Elements(a))), ')')
                    }
                    Node::Value(Value::Object(m)) => {
                        ("Object(", Items::One(Some(Node::Members(m))), ')')
                    }
                    Node::Number(Number::I64(n)) => {
                        ("I64(", Items::One(Some(Node::Scalar(n))), ')')
                    }
                    Node::Number(Number::U64(n)) => {
                        ("U64(", Items::One(Some(Node::Scalar(n))), ')')
                    }
                    Node::Number(Number::F64(n)) => {
                        ("F64(", Items::One(Some(Node::Scalar(n))), ')')
                    }
                    Node::Elements(a) => ("[", Items::Elements(a.iter()), ']'),
                    Node::Members(m) => ("[", Items::Members(m.iter()), ']'),
                    Node::Member((k, v)) => (
                        "(",
                        Items::Two(Some(Node::Scalar(k)), Some(Node::Value(v))),
                        ')',
                    ),
                };
                f.write_str(opening)?;
                open.push(Group {
                    items,
                    close,
                    started: false,
                });
            }
            let depth = open.len();
            let Some(group) = open.last_mut() else {
                return Ok(());
            };
            if let Some(node) = group.items.next() {
                if pretty {
                    if group.started {
                        f.write_char(',')?;
                    }
                    line(f, depth)?;
                } else if group.started {
                    f.write_str(", ")?;
                }
                group.started = true;
                next = Some(node);
            } else {
                if pretty && group.started {
                    f.write_char(',')?;
                    line(f, depth.saturating_sub(1))?;
                }
                f.write_char(group.close)?;
                open.pop();
            }
        }
    }
}

impl Value {
    /// Member lookup by name; linear, first match. `None` if not an object or absent.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The string, if this is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean, if this is one.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The integer as `i64`, if it is an integer that fits.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(Number::I64(n)) => Some(*n),
            _ => None,
        }
    }

    /// The integer as `u64`, if it is a non-negative integer.
    #[must_use]
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Number(Number::I64(n)) => u64::try_from(*n).ok(),
            Value::Number(Number::U64(n)) => Some(*n),
            _ => None,
        }
    }

    /// The number as `f64` (integers convert, possibly rounding).
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            #[allow(clippy::cast_precision_loss)]
            Value::Number(Number::I64(n)) => Some(*n as f64),
            #[allow(clippy::cast_precision_loss)]
            Value::Number(Number::U64(n)) => Some(*n as f64),
            Value::Number(Number::F64(n)) => Some(*n),
            _ => None,
        }
    }

    /// The elements, if this is an array.
    #[must_use]
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The members, if this is an object.
    #[must_use]
    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(m) => Some(m),
            _ => None,
        }
    }
}
