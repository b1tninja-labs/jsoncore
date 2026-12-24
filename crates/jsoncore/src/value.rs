//! The document model.

use std::fmt::{self, Write};
use std::iter;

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
/// itself, `-0.0 == 0.0`, and `{:?}` and `{:#?}` print the same text. Pretty output indents by depth, so its length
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

/// Iterative: each value is copied with `Null` in place of its children, which are then filled in from a heap stack.
impl Clone for Value {
    fn clone(&self) -> Self {
        let mut copy = Value::Null;
        let mut work = Vec::new();
        let mut next = Some((self, &mut copy));
        while let Some((source, slot)) = next {
            *slot = match source {
                Value::Null => Value::Null,
                Value::Bool(b) => Value::Bool(*b),
                Value::Number(n) => Value::Number(*n),
                Value::String(s) => Value::String(s.clone()),
                Value::Array(a) => Value::Array(a.iter().map(|_| Value::Null).collect()),
                Value::Object(m) => {
                    Value::Object(m.iter().map(|(k, _)| (k.clone(), Value::Null)).collect())
                }
            };
            match (source, slot) {
                (Value::Array(from), Value::Array(to)) => work.extend(from.iter().zip(to)),
                (Value::Object(from), Value::Object(to)) => {
                    work.extend(from.iter().zip(to).map(|((_, v), (_, slot))| (v, slot)));
                }
                _ => {}
            }
            next = work.pop();
        }
        copy
    }
}

/// Iterative: the pairs still to compare wait on a heap stack. There is no shortcut for a value compared with itself,
/// because a NaN inside it makes it unequal.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        let mut work = Vec::new();
        let mut next = Some((self, other));
        while let Some(pair) = next {
            match pair {
                (Value::Null, Value::Null) => {}
                (Value::Bool(a), Value::Bool(b)) if a == b => {}
                (Value::Number(a), Value::Number(b)) if a == b => {}
                (Value::String(a), Value::String(b)) if a == b => {}
                (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                    work.extend(a.iter().zip(b));
                }
                (Value::Object(a), Value::Object(b))
                    if a.iter().map(|(k, _)| k).eq(b.iter().map(|(k, _)| k)) =>
                {
                    work.extend(a.iter().zip(b).map(|((_, a), (_, b))| (a, b)));
                }
                _ => return false,
            }
            next = work.pop();
        }
        true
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

/// What is left to print.
enum Step<'a> {
    /// An item of the innermost open group.
    Item { node: Node<'a>, first: bool },
    /// The comma that pretty mode puts after every item.
    Comma,
    /// The end of the innermost open group.
    Close { text: char, empty: bool },
}

/// Queues the items of a group and its closing delimiter. The stack is last in, first out, hence the reversal.
fn group<'a>(
    steps: &mut Vec<Step<'a>>,
    items: impl DoubleEndedIterator<Item = Node<'a>> + ExactSizeIterator,
    close: char,
) {
    steps.push(Step::Close {
        text: close,
        empty: items.len() == 0,
    });
    steps.extend(items.enumerate().rev().map(|(i, node)| Step::Item {
        node,
        first: i == 0,
    }));
}

/// In pretty mode, a line break and `depth` levels of indent.
fn line(f: &mut fmt::Formatter<'_>, depth: usize) -> fmt::Result {
    f.write_str("\n")?;
    for _ in 0..depth {
        f.write_str("    ")?;
    }
    Ok(())
}

/// Iterative, and the same text as the derived impl for `{:?}` and `{:#?}`. Scalars are formatted with the caller's
/// `Formatter`, so flags such as `{:x?}` and `{:.2?}` reach them too.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pretty = f.alternate();
        let mut depth = 0_usize;
        let mut steps = Vec::new();
        let mut next = Some(Node::Value(self));
        loop {
            if let Some(node) = next.take() {
                // Each arm that does not `continue` opens a group.
                let opening = match node {
                    Node::Scalar(scalar) => {
                        scalar.fmt(f)?;
                        continue;
                    }
                    Node::Value(Value::Null) => {
                        f.write_str("Null")?;
                        continue;
                    }
                    Node::Value(Value::Bool(b)) => {
                        group(&mut steps, iter::once(Node::Scalar(b)), ')');
                        "Bool("
                    }
                    Node::Value(Value::Number(n)) => {
                        group(&mut steps, iter::once(Node::Number(n)), ')');
                        "Number("
                    }
                    Node::Value(Value::String(s)) => {
                        group(&mut steps, iter::once(Node::Scalar(s)), ')');
                        "String("
                    }
                    Node::Value(Value::Array(a)) => {
                        group(&mut steps, iter::once(Node::Elements(a)), ')');
                        "Array("
                    }
                    Node::Value(Value::Object(m)) => {
                        group(&mut steps, iter::once(Node::Members(m)), ')');
                        "Object("
                    }
                    Node::Number(Number::I64(n)) => {
                        group(&mut steps, iter::once(Node::Scalar(n)), ')');
                        "I64("
                    }
                    Node::Number(Number::U64(n)) => {
                        group(&mut steps, iter::once(Node::Scalar(n)), ')');
                        "U64("
                    }
                    Node::Number(Number::F64(n)) => {
                        group(&mut steps, iter::once(Node::Scalar(n)), ')');
                        "F64("
                    }
                    Node::Elements(a) => {
                        group(&mut steps, a.iter().map(Node::Value), ']');
                        "["
                    }
                    Node::Members(m) => {
                        group(&mut steps, m.iter().map(Node::Member), ']');
                        "["
                    }
                    Node::Member((k, v)) => {
                        group(
                            &mut steps,
                            [Node::Scalar(k), Node::Value(v)].into_iter(),
                            ')',
                        );
                        "("
                    }
                };
                f.write_str(opening)?;
                depth = depth.saturating_add(1);
                continue;
            }
            match steps.pop() {
                None => return Ok(()),
                Some(Step::Item { node, first }) => {
                    if pretty {
                        line(f, depth)?;
                        steps.push(Step::Comma);
                    } else if !first {
                        f.write_str(", ")?;
                    }
                    next = Some(node);
                }
                Some(Step::Comma) => f.write_char(',')?,
                Some(Step::Close { text, empty }) => {
                    depth = depth.saturating_sub(1);
                    if pretty && !empty {
                        line(f, depth)?;
                    }
                    f.write_char(text)?;
                }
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
