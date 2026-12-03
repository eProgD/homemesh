use crate::crypto::Cipher;
use crate::protocol::{Frame, FrameType, MAX_PACKET_SIZE, SessionId, TAG_SIZE, encode_header};

const MAX_PACKETS: u64 = 1 << 48;

/// Encrypted channel: packet numbering and replay protection of one session.
pub struct Channel {
    pub id: SessionId,
    cipher: Cipher,
    next_packet: u64,
    replay: ReplayWindow,
}

impl Channel {
    pub fn new(id: SessionId, cipher: Cipher) -> Self {
        Self {
            id,
            cipher,
            next_packet: 0,
            replay: ReplayWindow::default(),
        }
    }

    /// Returns `None` if the plaintext is too large or the packet numbers are used up.
    pub fn seal(&mut self, frame_type: FrameType, plaintext: &[u8]) -> Option<Vec<u8>> {
        if plaintext.len() > MAX_PACKET_SIZE || self.next_packet >= MAX_PACKETS {
            return None;
        }
        let number = self.next_packet;
        self.next_packet += 1;
        let header = encode_header(frame_type, &self.id, number, plaintext.len() + TAG_SIZE);
        let mut frame = header.to_vec();
        frame.extend(self.cipher.seal(number, &header, plaintext)?);
        Some(frame)
    }

    /// Returns `None` for replayed and forged frames.
    pub fn open(&mut self, frame: &Frame) -> Option<Vec<u8>> {
        let number = frame.packet_number;
        if number >= MAX_PACKETS || !self.replay.is_new(number) {
            return None;
        }
        let plaintext = self.cipher.open(number, frame.header, frame.body)?;
        self.replay.mark(number);
        Some(plaintext)
    }
}

const WINDOW: u64 = 1024;

#[derive(Default)]
struct ReplayWindow {
    /// One more than the highest number seen.
    next: u64,
    /// One bit for each of the `WINDOW` numbers below `next`, indexed modulo `WINDOW`.
    seen: [u64; (WINDOW / 64) as usize],
}

impl ReplayWindow {
    fn is_new(&self, number: u64) -> bool {
        let (word, bit) = Self::position(number);
        number >= self.next || (self.next - number <= WINDOW && self.seen[word] & bit == 0)
    }

    fn mark(&mut self, number: u64) {
        if number >= self.next {
            if number - self.next >= WINDOW {
                self.seen = Default::default();
            } else {
                for skipped in self.next..=number {
                    let (word, bit) = Self::position(skipped);
                    self.seen[word] &= !bit;
                }
            }
            self.next = number + 1;
        }
        let (word, bit) = Self::position(number);
        self.seen[word] |= bit;
    }

    fn position(number: u64) -> (usize, u64) {
        ((number % WINDOW / 64) as usize, 1 << (number % 64))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn replay_window_matches_a_simple_model() {
        let mut window = ReplayWindow::default();
        let mut seen = HashSet::new();
        let mut highest = 0;
        let mut random = 1u64;
        for _ in 0..200_000 {
            random = random
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let offset = (random >> 33) % 2100;
            // Mostly numbers below the highest one, sometimes a jump past the whole window.
            let number: u64 = match random >> 60 {
                0 => highest + offset,
                1..=4 => highest + offset % 4,
                _ => highest.saturating_sub(offset),
            };
            let expected = number + WINDOW > highest && !seen.contains(&number);
            assert_eq!(window.is_new(number), expected, "{number} after {highest}");
            if expected {
                window.mark(number);
                seen.insert(number);
                highest = highest.max(number);
            }
        }
    }
}
