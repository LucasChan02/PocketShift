//! Choosing the output frame rate.

use serde::{Serialize, Serializer};

use crate::probe::Stream;

/// A constant frame rate, as a reduced fraction. The PSP plays any constant
/// rate a source carries; 30000/1001 is the fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRate {
    numerator: u32,
    denominator: u32,
}

impl FrameRate {
    /// 24000/1001 (23.976 fps).
    pub const FILM: Self = Self::new(24000, 1001);
    /// 24 fps.
    pub const CINEMA: Self = Self::new(24, 1);
    /// 25 fps.
    pub const PAL: Self = Self::new(25, 1);
    /// 30000/1001 (29.97 fps), also the fallback.
    pub const NTSC: Self = Self::new(30000, 1001);
    /// 30 fps.
    pub const THIRTY: Self = Self::new(30, 1);
    /// 50 fps.
    pub const FIFTY: Self = Self::new(50, 1);
    /// 60 fps.
    pub const SIXTY: Self = Self::new(60, 1);

    /// Rates that have a conventional exact form, so that ffprobe's rounded
    /// decimals map back to them.
    const KNOWN: [Self; 15] = [
        Self::new(5, 1),
        Self::new(10, 1),
        Self::new(12, 1),
        Self::new(15, 1),
        Self::new(20, 1),
        Self::FILM,
        Self::CINEMA,
        Self::PAL,
        Self::NTSC,
        Self::THIRTY,
        Self::new(48, 1),
        Self::FIFTY,
        Self::new(60000, 1001),
        Self::SIXTY,
        Self::new(120000, 1001),
    ];

    const fn new(numerator: u32, denominator: u32) -> Self {
        Self {
            numerator,
            denominator,
        }
    }

    /// The value to give FFmpeg's `fps` filter.
    pub fn as_ffmpeg(self) -> String {
        if self.denominator == 1 {
            self.numerator.to_string()
        } else {
            format!("{}/{}", self.numerator, self.denominator)
        }
    }

    /// How ffprobe reports this rate ("24/1", "30000/1001").
    pub fn probe_string(self) -> String {
        format!("{}/{}", self.numerator, self.denominator)
    }

    /// Frames per second.
    pub fn fps(self) -> f64 {
        f64::from(self.numerator) / f64::from(self.denominator)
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
    /// The source rate is kept. Rounded decimals of conventional rates map to
    /// their exact forms. A rate above 120 fps is a timebase rather than a
    /// cadence, or more than the PSP can use; 30000/1001 is used when neither
    /// string is usable.
    pub fn from_rates(average: Option<&str>, base: Option<&str>) -> Self {
        [average, base]
            .into_iter()
            .flatten()
            .find_map(|text| parse_rate(text).filter(|rate| rate.fps() <= 120.5))
            .unwrap_or(Self::NTSC)
    }
}

impl Serialize for FrameRate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_ffmpeg())
    }
}

/// Parses `num/den` or a decimal. `0/0` and other junk give `None`.
fn parse_rate(text: &str) -> Option<FrameRate> {
    let text = text.trim();
    let (numerator, denominator) = match text.split_once('/') {
        Some((num, den)) => {
            let num = num.trim().parse::<f64>().ok()?;
            let den = den.trim().parse::<f64>().ok()?;
            if !num.is_finite() || !den.is_finite() || num <= 0.0 || den <= 0.0 {
                return None;
            }
            let value = num / den;
            if let Some(known) = FrameRate::KNOWN
                .iter()
                .find(|rate| (rate.fps() - value).abs() < 0.01)
            {
                return Some(*known);
            }
            let (num, den) = (num.round() as u32, den.round() as u32);
            let divisor = gcd(num, den);
            (num / divisor, den / divisor)
        }
        None => {
            let value = text.parse::<f64>().ok()?;
            if !value.is_finite() || value <= 0.0 {
                return None;
            }
            if let Some(known) = FrameRate::KNOWN
                .iter()
                .find(|rate| (rate.fps() - value).abs() < 0.01)
            {
                return Some(*known);
            }
            // Unusual rates keep up to six decimal places.
            let denominator = 1_000_000u32;
            let numerator = (value * f64::from(denominator)).round() as u32;
            let divisor = gcd(numerator, denominator);
            (numerator / divisor, denominator / divisor)
        }
    };
    Some(FrameRate::new(numerator, denominator))
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let rest = a % b;
        a = b;
        b = rest;
    }
    a.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rate: &str) -> String {
        FrameRate::from_rates(Some(rate), None).as_ffmpeg()
    }

    #[test]
    fn keeps_the_source_rate() {
        for rate in [
            "5",
            "10",
            "12",
            "15",
            "20",
            "24000/1001",
            "24",
            "25",
            "30000/1001",
            "30",
            "48",
            "50",
            "60000/1001",
            "60",
            "120",
        ] {
            assert_eq!(map(rate), rate);
        }
        assert_eq!(map("120000/1001"), "120000/1001");
    }

    #[test]
    fn rounds_conventional_decimals() {
        assert_eq!(map("23.976"), "24000/1001");
        assert_eq!(map("29.97"), "30000/1001");
        assert_eq!(map("59.94"), "60000/1001");
        assert_eq!(map("2997/100"), "30000/1001");
    }

    #[test]
    fn keeps_other_rates_as_given() {
        assert_eq!(map("47.952"), "5994/125");
        assert_eq!(map("48000/1001"), "48000/1001");
        assert_eq!(map("61"), "61");
    }

    #[test]
    fn falls_back_to_ntsc() {
        for rate in ["0/0", "1/0", "-30", "N/A", "", "1000/1", "90000/1", "240"] {
            assert_eq!(map(rate), "30000/1001", "{rate}");
        }
        assert_eq!(FrameRate::from_rates(None, None), FrameRate::NTSC);
    }

    #[test]
    fn uses_the_base_rate_only_when_the_average_is_unusable() {
        assert_eq!(
            FrameRate::from_rates(Some("0/0"), Some("25")),
            FrameRate::PAL
        );
        assert_eq!(
            FrameRate::from_rates(Some("24"), Some("25")),
            FrameRate::CINEMA
        );
    }
}
