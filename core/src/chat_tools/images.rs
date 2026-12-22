//! The images and the files of the user's messages, shown in the conversation as Claude Code shows
//! them (« image.png 735×112 », the image at a click):
//! - pasted in the editor: Claude Code keeps them in the transcript, in base64; they are
//!   written once to Mirador's cache (`chat-images/`, removed after a week) so the app can
//!   draw them;
//! - joined from Mirador: the message names them with `@path` (see `compose`); those mentions
//!   leave the message's text and become images, or files (« contrat.pdf »).

use super::links::{attachment_name, is_attachment, mentions_in, resolve};
use super::{is_image_path, relative_to};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Cached images older than this are removed.
const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);
/// Enough of a file to find a JPEG's size after its metadata.
const HEADER_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatImage {
    /// Absolute path of the image file.
    pub path: String,
    /// « image.png » for a pasted image, the file's name for a joined one.
    pub name: String,
    /// In pixels; 0 when the file does not tell.
    pub width: u32,
    pub height: u32,
}

impl ChatImage {
    /// « 735×112 »; `None` when the size is not known.
    pub fn size_label(&self) -> Option<String> {
        (self.width > 0 && self.height > 0).then(|| format!("{}×{}", self.width, self.height))
    }
}

/// A pasted image (`media_type`, base64 `data`) written to `dir` as `<stem>.<ext>`, unless it
/// already is. `None` when it does not decode or cannot be written.
pub fn store_pasted(dir: &Path, stem: &str, media_type: &str, data: &str) -> Option<ChatImage> {
    let ext = match media_type {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return None,
    };
    let stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{stem}.{ext}"));
    let (width, height) = if path.is_file() {
        file_size(&path).unwrap_or((0, 0))
    } else {
        let bytes = decode_base64(data)?;
        fs::create_dir_all(dir).ok()?;
        remove_old(dir);
        fs::write(&path, &bytes).ok()?;
        size(&bytes).unwrap_or((0, 0))
    };
    Some(ChatImage {
        path: path.to_string_lossy().into_owned(),
        name: format!("image.{}", if ext == "jpg" { "jpeg" } else { ext }),
        width,
        height,
    })
}

/// A file joined to a message, other than an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatFile {
    /// Absolute path; the file may be gone (Mirador's copies stay a week).
    pub path: String,
    /// Its name, as the user knows it.
    pub name: String,
}

/// A prompt, apart from what is joined to it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Joined {
    pub images: Vec<ChatImage>,
    pub files: Vec<ChatFile>,
    /// The prompt without their mentions.
    pub text: String,
}

/// What a prompt mentions with `@`, made absolute against `cwd`: the images that exist, the files
/// Mirador copied to join them, and those of the project on a last line of their own (as `compose`
/// writes them). A file named in a sentence stays there, by its path in the project.
pub fn joined(text: &str, cwd: Option<&Path>) -> Joined {
    let mut joined = Joined {
        text: text.to_string(),
        ..Joined::default()
    };
    let at_the_foot = foot_mentions(text);
    for mention in mentions_in(text) {
        let path = resolve(&mention, cwd);
        let exists = Path::new(&path).is_file();
        if exists && is_image_path(&mention) {
            let (width, height) = file_size(Path::new(&path)).unwrap_or((0, 0));
            joined.images.push(ChatImage {
                name: attachment_name(&path),
                path,
                width,
                height,
            });
        } else if is_attachment(&mention) || (exists && at_the_foot.contains(&mention)) {
            joined.files.push(ChatFile {
                name: attachment_name(&path),
                path,
            });
        } else {
            let inside = cwd
                .filter(|_| Path::new(&mention).is_absolute())
                .and_then(|cwd| relative_to(Path::new(&mention), cwd))
                .filter(|inside| !inside.is_empty());
            if let Some(inside) = inside {
                joined.text = joined.text.replace(
                    &written(&joined.text, &mention),
                    &super::compose::mention(&inside),
                );
            }
            continue;
        }
        let written = written(&joined.text, &mention);
        let spaced = format!("{written} ");
        let gone = if joined.text.contains(&spaced) {
            spaced
        } else {
            written
        };
        joined.text = joined.text.replace(&gone, "");
    }
    if joined.images.is_empty() && joined.files.is_empty() {
        return joined;
    }
    // The mentions' line, once empty, goes too.
    let lines: Vec<&str> = joined.text.lines().map(str::trim_end).collect();
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    joined.text = text.trim().to_string();
    joined
}

/// The mention as `text` holds it, quoted or not.
fn written(text: &str, mention: &str) -> String {
    let quoted = format!("@\"{mention}\"");
    if text.contains(&quoted) {
        quoted
    } else {
        format!("@{mention}")
    }
}

/// The mentions of the last line, when it holds nothing else.
fn foot_mentions(text: &str) -> Vec<String> {
    let last = text.trim_end().lines().next_back().unwrap_or_default();
    let mentions = mentions_in(last);
    let mut rest = last.to_string();
    for mention in &mentions {
        rest = rest.replace(&written(&rest, mention), "");
    }
    if rest.trim().is_empty() {
        mentions
    } else {
        Vec::new()
    }
}

/// Removes the cached images older than a week.
fn remove_old(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > KEEP);
        if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Width and height of an image file, from its first bytes.
pub fn file_size(path: &Path) -> Option<(u32, u32)> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(HEADER_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    size(&bytes)
}

/// Width and height of a PNG, JPEG, GIF or WebP image, from its header.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be32 = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    let le16 = |at: usize| -> Option<u32> {
        Some(u32::from(u16::from_le_bytes(
            bytes.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let le24 = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at + 3)?;
        Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
    };
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some((be32(16)?, be32(20)?));
    }
    if bytes.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return match bytes.get(12..16)? {
            b"VP8 " => Some((le16(26)? & 0x3fff, le16(28)? & 0x3fff)),
            b"VP8L" => {
                let b = bytes.get(21..25)?;
                let bits = u32::from_le_bytes(b.try_into().ok()?);
                Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
            }
            b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
            _ => None,
        };
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        let mut at = 2;
        while at + 9 < bytes.len() {
            if bytes[at] != 0xff {
                at += 1;
                continue;
            }
            let marker = bytes[at + 1];
            // Fill bytes, and markers without a length.
            if marker == 0xff {
                at += 1;
                continue;
            }
            if marker == 0x01 || (0xd0..=0xd9).contains(&marker) {
                at += 2;
                continue;
            }
            let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
            // Start of frame (baseline, progressive…), not DHT, JPG or DAC.
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
                let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
                return Some((u32::from(width), u32::from(height)));
            }
            at += 2 + length;
        }
    }
    None
}

/// Standard base64 (with or without padding; line breaks skipped).
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        }))
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        buffer = (buffer << 6) | value(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The folder pasted images are cached in.
pub fn cache_dir() -> PathBuf {
    crate::paths::data_dir().join("chat-images")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3×2 PNG's first bytes (signature and IHDR).
    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        bytes
    }

    fn encode(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
            for i in 0..=chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
            for _ in chunk.len()..3 {
                out.push('=');
            }
        }
        out
    }

    #[test]
    fn decodes_base64_and_reads_sizes() {
        assert_eq!(decode_base64("TWFu").unwrap(), b"Man");
        assert_eq!(decode_base64("TWE=").unwrap(), b"Ma");
        assert_eq!(decode_base64("TQ==").unwrap(), b"M");
        assert_eq!(decode_base64("TW\nFu").unwrap(), b"Man");
        assert!(decode_base64("T*Fu").is_none());
        let bytes = png(735, 112);
        assert_eq!(decode_base64(&encode(&bytes)).unwrap(), bytes);

        assert_eq!(size(&png(735, 112)), Some((735, 112)));
        assert_eq!(size(b"GIF89a\x10\x00\x20\x00"), Some((16, 32)));
        // JPEG: SOI, an APP0 segment, then SOF0 (8 bits, 480 high, 640 wide).
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00];
        jpeg.extend([0xff, 0xc0, 0x00, 0x11, 0x08, 0x01, 0xe0, 0x02, 0x80, 0x03]);
        assert_eq!(size(&jpeg), Some((640, 480)));
        assert_eq!(size(b"not an image"), None);
    }

    #[test]
    fn stores_a_pasted_image_once() {
        let dir = tempfile::tempdir().unwrap();
        let data = encode(&png(735, 112));
        let image = store_pasted(dir.path(), "abc:0", "image/png", &data).unwrap();
        assert_eq!(image.name, "image.png");
        assert_eq!((image.width, image.height), (735, 112));
        assert!(image.path.ends_with("abc_0.png"));
        assert_eq!(fs::read(&image.path).unwrap(), png(735, 112));
        // Read again from the file, without decoding.
        let again = store_pasted(dir.path(), "abc:0", "image/png", "!!").unwrap();
        assert_eq!(again, image);
        assert!(store_pasted(dir.path(), "x", "image/tiff", &data).is_none());
    }

    #[test]
    fn joined_images_leave_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let attachments = dir.path().join(".mirador/attachments");
        fs::create_dir_all(&attachments).unwrap();
        fs::write(attachments.join("20261207-174101-capture.png"), png(40, 30)).unwrap();
        fs::write(dir.path().join("notes.md"), "x").unwrap();
        let text = "Regarde l'en-tête\n\n@.mirador/attachments/20261207-174101-capture.png @notes.md @absente.png";
        let found = joined(text, Some(dir.path()));
        assert_eq!(found.images.len(), 1);
        assert_eq!(found.images[0].name, "capture.png");
        assert_eq!((found.images[0].width, found.images[0].height), (40, 30));
        assert_eq!(found.files.len(), 1);
        assert_eq!(found.files[0].name, "notes.md");
        assert_eq!(found.text, "Regarde l'en-tête\n\n@absente.png");

        let found = joined(
            "@.mirador/attachments/20261207-174101-capture.png",
            Some(dir.path()),
        );
        assert_eq!(found.images.len(), 1);
        assert_eq!(found.text, "");

        let found = joined("Sans image", Some(dir.path()));
        assert!(found.images.is_empty() && found.files.is_empty());
        assert_eq!(found.text, "Sans image");
    }

    #[test]
    fn joined_files_leave_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        fs::write(folder.join("mes notes.md"), "x").unwrap();
        fs::write(folder.join("a.ts"), "x").unwrap();
        let full = |path: &str| folder.join(path).to_string_lossy().into_owned();
        let names = |found: &Joined| -> Vec<String> {
            found.files.iter().map(|f| f.name.clone()).collect()
        };
        // By their full paths, as a session at work gets them; a copy Mirador removed since.
        let gone = full(".mirador/attachments/20261222-165709-Exemple-Logo.pdf");
        let found = joined(
            &format!("Voici\n\n@{gone} @\"{}\" ", full("mes notes.md")),
            Some(folder),
        );
        assert_eq!(names(&found), ["Exemple-Logo.pdf", "mes notes.md"]);
        assert_eq!(found.files[0].path, gone);
        assert_eq!(found.text, "Voici");
        // After a command, on its line.
        let found = joined(&format!("/revue @{gone}"), Some(folder));
        assert_eq!(names(&found), ["Exemple-Logo.pdf"]);
        assert_eq!(found.text, "/revue");
        // In a sentence: it stays there, by its path in the project.
        let found = joined(&format!("Dans @{} il manque", full("a.ts")), Some(folder));
        assert_eq!(found.files, []);
        assert_eq!(found.text, "Dans @a.ts il manque");
        // Not a file.
        let found = joined("Demande à @claude\n@src/", Some(folder));
        assert_eq!(
            (names(&found).len(), found.text.as_str()),
            (0, "Demande à @claude\n@src/")
        );
    }
}
