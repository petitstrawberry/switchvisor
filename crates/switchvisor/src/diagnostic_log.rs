//! Bounded, byte-oriented diagnostic history with independent reader cursors.

pub const CAPACITY: usize = 16 * 1024;

pub struct Log {
    bytes: [u8; CAPACITY],
    end: u64,
}

impl Default for Log {
    fn default() -> Self {
        Self::new()
    }
}

impl Log {
    pub const fn new() -> Self {
        Self {
            bytes: [0; CAPACITY],
            end: 0,
        }
    }

    pub fn append(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.bytes[(self.end % CAPACITY as u64) as usize] = byte;
            self.end += 1;
        }
    }

    /// Return the copied byte count and the next absolute cursor.
    pub fn read(&self, cursor: u64, output: &mut [u8]) -> (usize, u64) {
        let oldest = self.end.saturating_sub(CAPACITY as u64);
        let start = cursor.clamp(oldest, self.end);
        let count = (self.end - start).min(output.len() as u64) as usize;
        let position = (start % CAPACITY as u64) as usize;
        for (offset, byte) in output[..count].iter_mut().enumerate() {
            *byte = self.bytes[(position + offset) % CAPACITY];
        }
        (count, start + count as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_are_independent_and_stop_at_the_end() {
        let mut log = Log::new();
        let mut output = [0; 4];
        assert_eq!(log.read(0, &mut output), (0, 0));
        log.append(b"first");
        log.append(b" second");
        assert_eq!(log.read(0, &mut output), (4, 4));
        assert_eq!(&output, b"firs");
        assert_eq!(log.read(0, &mut output), (4, 4));
        assert_eq!(log.read(10, &mut output), (2, 12));
        assert_eq!(&output[..2], b"nd");
        assert_eq!(log.read(12, &mut output), (0, 12));
        assert_eq!(log.read(u64::MAX, &mut output), (0, 12));
    }

    #[test]
    fn stale_cursors_resume_at_the_oldest_retained_byte() {
        let mut log = Log::new();
        log.append(&[b'x'; CAPACITY - 2]);
        log.append(b"12345678");
        let mut output = [0; 6];
        assert_eq!(log.read(0, &mut output), (6, 12));
        assert_eq!(&output, b"xxxxxx");
        assert_eq!(
            log.read((CAPACITY - 2) as u64, &mut output),
            (6, (CAPACITY + 4) as u64)
        );
        assert_eq!(&output, b"123456");
    }
}
