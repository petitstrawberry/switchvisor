use switchvisor::control::{Command, ParseError, Parser};

fn parse(bytes: &[u8]) -> Vec<Result<Command, ParseError>> {
    let mut parser = Parser::new();
    bytes.iter().filter_map(|&byte| parser.push(byte)).collect()
}

#[test]
fn commands_accept_lf_or_crlf_and_ignore_empty_lines() {
    assert_eq!(
        parse(b"\nping\nstatus\r\nreboot\nreboot-rcm\r\n"),
        [
            Ok(Command::Ping),
            Ok(Command::Status),
            Ok(Command::Reboot),
            Ok(Command::RebootRcm),
        ]
    );
}

#[test]
fn malformed_lines_are_bounded_and_recovery_starts_at_the_next_line() {
    let mut input = vec![b'x'; 65];
    input.extend_from_slice(b"\nping\nunknown\ninvalid\0line\nstatus\n");
    assert_eq!(
        parse(&input),
        [
            Err(ParseError::LineTooLong),
            Ok(Command::Ping),
            Err(ParseError::UnknownCommand),
            Err(ParseError::InvalidEncoding),
            Ok(Command::Status),
        ]
    );
}

#[test]
fn trace_commands_take_decimal_or_hex_arguments() {
    assert_eq!(
        parse(b"trace start 0x700e21c8 4\ntrace  stop\ntrace read\ntrace read 0X1f\n"),
        [
            Ok(Command::TraceStart {
                address: 0x700e_21c8,
                length: 4,
            }),
            Ok(Command::TraceStop),
            Ok(Command::TraceRead { cursor: 0 }),
            Ok(Command::TraceRead { cursor: 0x1f }),
        ]
    );
}

#[test]
fn trace_arguments_are_checked() {
    assert_eq!(
        parse(
            b"trace start 0x700e21c8\ntrace start 0x 4\ntrace start +1 4\n\
              trace read 18446744073709551616\ntrace stop now\nping extra\ntrace\ntrace go\n"
        ),
        [
            Err(ParseError::InvalidArgument),
            Err(ParseError::InvalidArgument),
            Err(ParseError::InvalidArgument),
            Err(ParseError::InvalidArgument),
            Err(ParseError::InvalidArgument),
            Err(ParseError::InvalidArgument),
            Err(ParseError::UnknownCommand),
            Err(ParseError::UnknownCommand),
        ]
    );
}
