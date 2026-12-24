//! The document model.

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
/// These do not recurse on the depth of the value: dropping it, and [`crate::encode`], which also refuses nesting
/// beyond [`crate::EncodeOptions::max_depth`].
///
/// These are derived and **do recurse**, one level or more of the call stack per level of nesting, so a deep enough
/// value overflows the stack and aborts the process: `clone` (and `clone_from`), `==` and `!=`, and `Debug`
/// formatting (`{:?}`, `{:#?}`, and so `assert_eq!`, `dbg!` and `unwrap_err` on a result holding a `Value`).
/// Bound the depth of a hand-built value before using them.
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
#[derive(Clone, Debug, PartialEq)]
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
