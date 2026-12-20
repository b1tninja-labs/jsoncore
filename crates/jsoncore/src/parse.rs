//! The parser.

use crate::{Error, ErrorKind, Options, Value};

/// Parses one JSON text. Not implemented yet.
///
/// # Errors
/// Always, until the rows land.
pub fn parse(_input: &[u8], _options: &Options) -> Result<Value, Error> {
    Err(Error {
        kind: ErrorKind::UnexpectedEnd,
        offset: 0,
        line: 1,
        column: 1,
    })
}
