//! The encoder.

use crate::{EncodeOptions, Error, ErrorKind, Value};

/// Encodes a value. Not implemented yet.
///
/// # Errors
/// Always, until the rows land.
pub fn encode(_value: &Value, _options: &EncodeOptions) -> Result<Vec<u8>, Error> {
    Err(Error {
        kind: ErrorKind::NonFinite,
        offset: 0,
        line: 0,
        column: 0,
    })
}
