//! Boot-entry settings from Hekate's BL33 environment.

use crate::{BL33_LOAD_BASE, payload::BootMode};

pub const ENV_SIZE: u64 = 256 * 1024;
pub const ENV_BASE: u64 = BL33_LOAD_BASE - ENV_SIZE;
pub const ENV_MAGIC_ADDRESS: u64 = ENV_BASE - 4;
pub const ENV_MAGIC: u32 = 0x3333_4c42;

const MODE_KEY: &[u8] = b"switchvisor_mode=";

#[derive(Debug, PartialEq, Eq)]
pub enum ModeError {
    InvalidValue,
    DuplicateKey,
    Unterminated,
}

/// Hekate emits newline-separated assignments followed by a NUL.
pub fn boot_mode(
    magic: u32,
    bytes: impl IntoIterator<Item = u8>,
) -> Result<Option<BootMode>, ModeError> {
    if magic != ENV_MAGIC {
        return Ok(None);
    }

    let mut mode = None;
    let mut line = [0; MODE_KEY.len() + b"hypervisor".len()];
    let mut length = 0;
    for byte in bytes.into_iter().take(ENV_SIZE as usize) {
        if byte != b'\n' && byte != 0 {
            if let Some(slot) = line.get_mut(length) {
                *slot = byte;
            }
            length += 1;
            continue;
        }
        if length >= MODE_KEY.len() && line.starts_with(MODE_KEY) {
            let selected = match line.get(MODE_KEY.len()..length) {
                Some(b"hypervisor") => BootMode::Hypervisor,
                Some(b"loader") => BootMode::Loader,
                _ => return Err(ModeError::InvalidValue),
            };
            if mode.replace(selected).is_some() {
                return Err(ModeError::DuplicateKey);
            }
        }
        if byte == 0 {
            return Ok(mode);
        }
        length = 0;
    }
    Err(ModeError::Unterminated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_exact_key_in_a_valid_environment() {
        let loader = b"l4t=1\nboot_prefixes=/switchroot/switchvisor/\nswitchvisor_mode=loader\n\0";
        assert_eq!(
            boot_mode(ENV_MAGIC, loader.iter().copied()),
            Ok(Some(BootMode::Loader))
        );
        assert_eq!(
            boot_mode(ENV_MAGIC, b"switchvisor_mode=hypervisor\0".iter().copied()),
            Ok(Some(BootMode::Hypervisor))
        );
        assert_eq!(
            boot_mode(
                ENV_MAGIC,
                b"other_switchvisor_mode=loader\n\0".iter().copied()
            ),
            Ok(None)
        );
        assert_eq!(boot_mode(0, loader.iter().copied()), Ok(None));
        assert_eq!(
            boot_mode(ENV_MAGIC, b"\0switchvisor_mode=loader\n".iter().copied()),
            Ok(None)
        );
    }

    #[test]
    fn rejects_invalid_duplicate_or_unterminated_settings() {
        for bytes in [
            &b"switchvisor_mode=\n\0"[..],
            b"switchvisor_mode=hypervisor-extra-long\n\0",
        ] {
            assert_eq!(
                boot_mode(ENV_MAGIC, bytes.iter().copied()),
                Err(ModeError::InvalidValue)
            );
        }
        let duplicate = b"switchvisor_mode=loader\nswitchvisor_mode=hypervisor\n\0";
        assert_eq!(
            boot_mode(ENV_MAGIC, duplicate.iter().copied()),
            Err(ModeError::DuplicateKey)
        );
        let oversized = core::iter::repeat_n(b'x', ENV_SIZE as usize).chain([0]);
        assert_eq!(
            boot_mode(ENV_MAGIC, oversized),
            Err(ModeError::Unterminated)
        );
    }
}
