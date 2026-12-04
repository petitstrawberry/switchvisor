//! Boot-entry settings from Hekate's BL33 environment.

use crate::{BL33_LOAD_BASE, payload::BootMode};

pub const ENV_SIZE: u64 = 256 * 1024;
pub const ENV_BASE: u64 = BL33_LOAD_BASE - ENV_SIZE;
pub const ENV_MAGIC_ADDRESS: u64 = ENV_BASE - 4;
pub const ENV_MAGIC: u32 = 0x3333_4c42;

const MODE_KEY: &[u8] = b"switchvisor_mode=";
const USB_KEY: &[u8] = b"switchvisor_usb=";
const LINE_SIZE: usize = MODE_KEY.len() + b"hypervisor".len();

/// Entry settings that override the packaged defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub mode: Option<BootMode>,
    /// `Some(false)` leaves the physical USB controller with the guest even
    /// when the payload was packaged with USB console, control or network.
    pub usb: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Mode,
    Usb,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SettingError {
    InvalidValue(Key),
    DuplicateKey(Key),
    Unterminated,
}

/// Hekate emits newline-separated assignments followed by a NUL.
pub fn settings(magic: u32, bytes: impl IntoIterator<Item = u8>) -> Result<Settings, SettingError> {
    let mut settings = Settings::default();
    if magic != ENV_MAGIC {
        return Ok(settings);
    }

    let mut line = [0; LINE_SIZE];
    let mut length = 0;
    for byte in bytes.into_iter().take(ENV_SIZE as usize) {
        if byte != b'\n' && byte != 0 {
            if let Some(slot) = line.get_mut(length) {
                *slot = byte;
            }
            length += 1;
            continue;
        }
        // A line longer than the buffer is truncated, so its value can never
        // match; `get` below then reports it as invalid.
        if length >= MODE_KEY.len() && line.starts_with(MODE_KEY) {
            let selected = match line.get(MODE_KEY.len()..length) {
                Some(b"hypervisor") => BootMode::Hypervisor,
                Some(b"loader") => BootMode::Loader,
                _ => return Err(SettingError::InvalidValue(Key::Mode)),
            };
            if settings.mode.replace(selected).is_some() {
                return Err(SettingError::DuplicateKey(Key::Mode));
            }
        } else if length >= USB_KEY.len() && line.starts_with(USB_KEY) {
            let selected = match line.get(USB_KEY.len()..length) {
                Some(b"on") => true,
                Some(b"off") => false,
                _ => return Err(SettingError::InvalidValue(Key::Usb)),
            };
            if settings.usb.replace(selected).is_some() {
                return Err(SettingError::DuplicateKey(Key::Usb));
            }
        }
        if byte == 0 {
            return Ok(settings);
        }
        length = 0;
    }
    Err(SettingError::Unterminated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(bytes: &[u8]) -> Result<Option<BootMode>, SettingError> {
        settings(ENV_MAGIC, bytes.iter().copied()).map(|settings| settings.mode)
    }

    fn usb(bytes: &[u8]) -> Result<Option<bool>, SettingError> {
        settings(ENV_MAGIC, bytes.iter().copied()).map(|settings| settings.usb)
    }

    #[test]
    fn reads_only_the_exact_key_in_a_valid_environment() {
        let loader = b"l4t=1\nboot_prefixes=/switchroot/switchvisor/\nswitchvisor_mode=loader\n\0";
        assert_eq!(mode(loader), Ok(Some(BootMode::Loader)));
        assert_eq!(
            mode(b"switchvisor_mode=hypervisor\0"),
            Ok(Some(BootMode::Hypervisor))
        );
        assert_eq!(mode(b"other_switchvisor_mode=loader\n\0"), Ok(None));
        assert_eq!(settings(0, loader.iter().copied()), Ok(Settings::default()));
        assert_eq!(mode(b"\0switchvisor_mode=loader\n"), Ok(None));
    }

    #[test]
    fn reads_the_usb_setting_independently_of_the_mode() {
        assert_eq!(
            settings(
                ENV_MAGIC,
                b"l4t=1\nswitchvisor_usb=off\nswitchvisor_mode=hypervisor\n\0"
                    .iter()
                    .copied()
            ),
            Ok(Settings {
                mode: Some(BootMode::Hypervisor),
                usb: Some(false),
            })
        );
        assert_eq!(usb(b"switchvisor_usb=on\0"), Ok(Some(true)));
        assert_eq!(usb(b"l4t=1\n\0"), Ok(None));
        assert_eq!(usb(b"other_switchvisor_usb=off\n\0"), Ok(None));
    }

    #[test]
    fn rejects_invalid_duplicate_or_unterminated_settings() {
        for bytes in [
            &b"switchvisor_mode=\n\0"[..],
            b"switchvisor_mode=hypervisor-extra-long\n\0",
        ] {
            assert_eq!(mode(bytes), Err(SettingError::InvalidValue(Key::Mode)));
        }
        for bytes in [
            &b"switchvisor_usb=\n\0"[..],
            b"switchvisor_usb=0\n\0",
            b"switchvisor_usb=offline\n\0",
        ] {
            assert_eq!(usb(bytes), Err(SettingError::InvalidValue(Key::Usb)));
        }
        assert_eq!(
            mode(b"switchvisor_mode=loader\nswitchvisor_mode=hypervisor\n\0"),
            Err(SettingError::DuplicateKey(Key::Mode))
        );
        assert_eq!(
            usb(b"switchvisor_usb=off\nswitchvisor_usb=on\n\0"),
            Err(SettingError::DuplicateKey(Key::Usb))
        );
        let oversized = core::iter::repeat_n(b'x', ENV_SIZE as usize).chain([0]);
        assert_eq!(
            settings(ENV_MAGIC, oversized),
            Err(SettingError::Unterminated)
        );
    }
}
