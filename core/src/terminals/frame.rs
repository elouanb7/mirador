//! What Mirador sends to a terminal's keeper: the keys typed, and the size of the view. Each is
//! one byte telling which, its length, then its bytes. (Claude Code's own terminal has one size
//! for life: its keeper takes the bytes as they come.)

use super::Size;

const INPUT: u8 = 0;
const RESIZE: u8 = 1;
const HEADER: usize = 5;
/// A frame longer than this is not Mirador's.
const MAX_LENGTH: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Input(Vec<u8>),
    Resize(Size),
}

impl Frame {
    pub fn encode(&self) -> Vec<u8> {
        let (kind, payload) = match self {
            Self::Input(bytes) => (INPUT, bytes.clone()),
            Self::Resize(size) => {
                let mut payload = size.rows.to_be_bytes().to_vec();
                payload.extend(size.cols.to_be_bytes());
                (RESIZE, payload)
            }
        };
        let mut frame = vec![kind];
        frame.extend((payload.len() as u32).to_be_bytes());
        frame.extend(payload);
        frame
    }
}

/// Puts the frames back together, however the socket cut them.
#[derive(Debug, Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    /// The frames completed by `bytes`; `None` when this is not a stream of frames.
    pub fn push(&mut self, bytes: &[u8]) -> Option<Vec<Frame>> {
        self.pending.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let Some(header) = self.pending.first_chunk::<HEADER>() else {
                return Some(frames);
            };
            let kind = header[0];
            let length = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
            if length > MAX_LENGTH {
                return None;
            }
            let Some(payload) = self.pending.get(HEADER..HEADER + length) else {
                return Some(frames);
            };
            frames.push(match (kind, payload) {
                (INPUT, bytes) => Frame::Input(bytes.to_vec()),
                (RESIZE, &[r0, r1, c0, c1]) => Frame::Resize(Size {
                    rows: u16::from_be_bytes([r0, r1]),
                    cols: u16::from_be_bytes([c0, c1]),
                }),
                _ => return None,
            });
            self.pending.drain(..HEADER + length);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_any_cut() {
        let frames = [
            Frame::Input(b"ls\r".to_vec()),
            Frame::Resize(Size {
                rows: 40,
                cols: 300,
            }),
            Frame::Input(Vec::new()),
            Frame::Input("é".repeat(400).into_bytes()),
        ];
        let stream: Vec<u8> = frames.iter().flat_map(Frame::encode).collect();
        for cut in [1, 3, 7, stream.len()] {
            let mut decoder = Decoder::default();
            let read: Vec<Frame> = stream
                .chunks(cut)
                .flat_map(|chunk| decoder.push(chunk).unwrap())
                .collect();
            assert_eq!(read, frames, "{cut}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(Decoder::default().push(b"\x07\0\0\0\x01a"), None);
        assert_eq!(Decoder::default().push(b"\0\xff\xff\xff\xff"), None);
        assert_eq!(Decoder::default().push(b"\x01\0\0\0\x01a"), None);
    }
}
