//! Subtitle files in other text encodings.
//!
//! FFmpeg reads subtitle text as UTF-8. Many Chinese, Japanese and Korean
//! files are GBK, Big5, Shift_JIS, EUC-KR or UTF-16, so those are converted
//! before FFmpeg sees them.

use std::fs;
use std::path::{Path, PathBuf};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;

use crate::{Error, Result};

/// Larger files are not text subtitles.
const LIMIT: u64 = 32 * 1024 * 1024;

/// The text of `bytes` as UTF-8, or `None` when they are UTF-8 already.
pub fn to_utf8(bytes: &[u8]) -> Option<String> {
    let encoding = match Encoding::for_bom(bytes) {
        Some((encoding, _)) if encoding == encoding_rs::UTF_8 => return None,
        Some((encoding, _)) => encoding,
        None if std::str::from_utf8(bytes).is_ok() => return None,
        None => {
            let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
            detector.feed(bytes, true);
            detector.guess(None, Utf8Detection::Deny)
        }
    };
    // `decode` also drops the byte order mark.
    Some(encoding.decode(bytes).0.into_owned())
}

/// Returns `file`, or a UTF-8 copy of it inside `work` when it needs one.
pub fn utf8_subtitle(file: &Path, work: &Path) -> Result<PathBuf> {
    let missing = || Error::SubtitleMissing(file.display().to_string());
    let size = fs::metadata(file).map_err(|_| missing())?.len();
    if size > LIMIT {
        return Err(Error::SubtitleTooLarge);
    }
    let Some(text) = to_utf8(&fs::read(file).map_err(|_| missing())?) else {
        return Ok(file.to_owned());
    };
    let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("ass");
    let copy = work.join(format!("subtitle.{extension}"));
    fs::write(&copy, text)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_legacy_encodings_and_leaves_utf8_alone() {
        let line = |text: &str| format!("1\n00:00:00,000 --> 00:00:02,000\n{text}\n").repeat(8);
        for (encoding, text) in [
            (encoding_rs::GBK, "我们今天去看电影，这是一个很好的故事。"),
            (encoding_rs::BIG5, "我們今天去看電影，這是一個很好的故事。"),
            (
                encoding_rs::SHIFT_JIS,
                "今日は映画を見に行きます。とても面白いですね。",
            ),
            (
                encoding_rs::EUC_KR,
                "오늘은 영화를 보러 갑니다. 정말 재미있는 이야기입니다.",
            ),
        ] {
            let original = line(text);
            let bytes = encoding.encode(&original).0.into_owned();
            assert_eq!(to_utf8(&bytes), Some(original), "{}", encoding.name());
        }
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("字幕".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(to_utf8(&utf16).as_deref(), Some("字幕"));
        assert_eq!(to_utf8("字幕".as_bytes()), None);
        assert_eq!(to_utf8(b"\xEF\xBB\xBFplain"), None);
    }
}
