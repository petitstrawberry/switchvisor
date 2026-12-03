//! Allocation-free command parsing for the EL2 control CDC port.

pub const MAX_LINE_SIZE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Ping,
    Status,
    Reboot,
    RebootRcm,
    /// Watch guest accesses to `[address, address + length)`.
    TraceStart {
        address: u64,
        length: u64,
    },
    TraceStop,
    /// Return the next page of retained trace records from `cursor`.
    TraceRead {
        cursor: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    InvalidEncoding,
    LineTooLong,
    UnknownCommand,
    InvalidArgument,
}

pub struct Parser {
    bytes: [u8; MAX_LINE_SIZE],
    length: usize,
    error: Option<ParseError>,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub const fn new() -> Self {
        Self {
            bytes: [0; MAX_LINE_SIZE],
            length: 0,
            error: None,
        }
    }

    /// Consume one byte. A result is returned only when a complete non-empty
    /// line or a malformed line ends at `\n`.
    pub fn push(&mut self, byte: u8) -> Option<Result<Command, ParseError>> {
        if byte == b'\n' {
            let error = self.error.take();
            let mut length = self.length;
            self.length = 0;
            if length != 0 && self.bytes[length - 1] == b'\r' {
                length -= 1;
            }
            if let Some(error) = error {
                return Some(Err(error));
            }
            if length == 0 {
                return None;
            }
            return Some(parse_line(&self.bytes[..length]));
        }
        if self.error.is_some() {
            return None;
        }
        if !byte.is_ascii() || (byte.is_ascii_control() && byte != b'\r') {
            self.error = Some(ParseError::InvalidEncoding);
        } else if self.length == self.bytes.len() {
            self.error = Some(ParseError::LineTooLong);
        } else {
            self.bytes[self.length] = byte;
            self.length += 1;
        }
        None
    }
}

fn parse_line(line: &[u8]) -> Result<Command, ParseError> {
    let mut words = line
        .split(|byte| *byte == b' ')
        .filter(|word| !word.is_empty());
    let command = match words.next().ok_or(ParseError::UnknownCommand)? {
        b"ping" => Command::Ping,
        b"status" => Command::Status,
        b"reboot" => Command::Reboot,
        b"reboot-rcm" => Command::RebootRcm,
        b"trace" => match words.next() {
            Some(b"start") => Command::TraceStart {
                address: number(words.next())?,
                length: number(words.next())?,
            },
            Some(b"stop") => Command::TraceStop,
            Some(b"read") => Command::TraceRead {
                cursor: match words.next() {
                    Some(word) => number(Some(word))?,
                    None => 0,
                },
            },
            _ => return Err(ParseError::UnknownCommand),
        },
        _ => return Err(ParseError::UnknownCommand),
    };
    if words.next().is_some() {
        return Err(ParseError::InvalidArgument);
    }
    Ok(command)
}

/// Decimal or `0x`-prefixed hexadecimal, as `switchvisorctl` and `swvctl` accept.
fn number(word: Option<&[u8]>) -> Result<u64, ParseError> {
    let word = word.ok_or(ParseError::InvalidArgument)?;
    let (digits, radix) = match word {
        [b'0', b'x' | b'X', rest @ ..] => (rest, 16),
        _ => (word, 10),
    };
    let digits = core::str::from_utf8(digits).map_err(|_| ParseError::InvalidArgument)?;
    // from_str_radix accepts a leading '+'; the wire format does not.
    if digits.starts_with('+') {
        return Err(ParseError::InvalidArgument);
    }
    u64::from_str_radix(digits, radix).map_err(|_| ParseError::InvalidArgument)
}
