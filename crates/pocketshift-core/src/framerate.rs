//! Choosing the output frame rate. Ports `frame_rate()` from `media.py`.

use serde::{Serialize, Serializer};

use crate::probe::Stream;

/// The cadences PocketShift writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRate {
    /// 24000/1001 (23.976 fps).
    Film,
    /// 24 fps.
    Cinema,
    /// 25 fps.
    Pal,
    /// 30000/1001 (29.97 fps), also the fallback.
    Ntsc,
    /// 30 fps.
    Thirty,
}

impl FrameRate {
    const ALL: [Self; 5] = [
        Self::Film,
        Self::Cinema,
        Self::Pal,
        Self::Ntsc,
        Self::Thirty,
    ];

    /// The value to give FFmpeg's `fps` filter.
    pub fn as_ffmpeg(self) -> &'static str {
        match self {
            Self::Film => "24000/1001",
            Self::Cinema => "24",
            Self::Pal => "25",
            Self::Ntsc => "30000/1001",
            Self::Thirty => "30",
        }
    }

    /// How ffprobe reports this rate ("24/1", "30000/1001").
    pub fn probe_string(self) -> String {
        let rate = self.as_ffmpeg();
        if rate.contains('/') {
            rate.to_owned()
        } else {
            format!("{rate}/1")
        }
    }

    /// Frames per second.
    pub fn fps(self) -> f64 {
        match self {
            Self::Film => 24000.0 / 1001.0,
            Self::Cinema => 24.0,
            Self::Pal => 25.0,
            Self::Ntsc => 30000.0 / 1001.0,
            Self::Thirty => 30.0,
        }
    }

    /// Picks the output cadence for a video stream, preferring its average
    /// rate over its base rate.
    pub fn for_stream(stream: &Stream) -> Self {
        Self::from_rates(
            stream.avg_frame_rate.as_deref(),
            stream.r_frame_rate.as_deref(),
        )
    }

    /// Same as [`Self::for_stream`] from ffprobe's two rate strings.
    ///
    /// Common film and TV cadences are retained, 48/50/60 fps sources are
    /// halved, and anything else becomes 29.97.
    pub fn from_rates(average: Option<&str>, base: Option<&str>) -> Self {
        let Some(mut fps) = [average, base]
            .into_iter()
            .flatten()
            .filter_map(parse_rate)
            .find(|fps| *fps > 0.0)
        else {
            return Self::Ntsc;
        };
        while fps > 60.1 {
            fps /= 2.0;
        }
        if (47.8..=60.1).contains(&fps) {
            fps /= 2.0;
        }
        Self::ALL
            .into_iter()
            .find(|rate| (fps - rate.fps()).abs() < 0.01)
            .unwrap_or(Self::Ntsc)
    }
}

impl Serialize for FrameRate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_ffmpeg())
    }
}

/// Parses `num/den` or a decimal. `0/0` and other junk give `None`.
fn parse_rate(text: &str) -> Option<f64> {
    let value = match text.split_once('/') {
        Some((num, den)) => num.trim().parse::<f64>().ok()? / den.trim().parse::<f64>().ok()?,
        None => text.trim().parse().ok()?,
    };
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rate: &str) -> &'static str {
        FrameRate::from_rates(Some(rate), None).as_ffmpeg()
    }

    #[test]
    fn keeps_common_cadences() {
        for rate in ["24000/1001", "24", "25", "30000/1001", "30"] {
            assert_eq!(map(rate), rate);
        }
        assert_eq!(map("23.976"), "24000/1001");
        assert_eq!(map("2997/100"), "30000/1001");
    }

    #[test]
    fn halves_high_rates() {
        assert_eq!(map("50"), "25");
        assert_eq!(map("60"), "30");
        assert_eq!(map("60000/1001"), "30000/1001");
        assert_eq!(map("48000/1001"), "24000/1001");
        assert_eq!(map("120"), "30");
        assert_eq!(map("100"), "25");
        assert_eq!(map("240000/1001"), "30000/1001");
    }

    #[test]
    fn falls_back_to_ntsc() {
        for rate in ["15", "12", "0/0", "1/0", "-30", "N/A", ""] {
            assert_eq!(map(rate), "30000/1001", "{rate}");
        }
        assert_eq!(FrameRate::from_rates(None, None), FrameRate::Ntsc);
    }

    #[test]
    fn uses_the_base_rate_only_when_the_average_is_unusable() {
        assert_eq!(
            FrameRate::from_rates(Some("0/0"), Some("25")),
            FrameRate::Pal
        );
        assert_eq!(
            FrameRate::from_rates(Some("24"), Some("25")),
            FrameRate::Cinema
        );
    }
}
