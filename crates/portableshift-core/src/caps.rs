//! Optional FFmpeg features that improve quality when the build has them.

use serde::{Deserialize, Serialize};

use crate::tools::{Tools, lists_feature};

/// What the FFmpeg build offers beyond the required features.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capabilities {
    /// Apple's AAC encoder, preferred over FFmpeg's own.
    pub aac_at: bool,
    /// Fraunhofer AAC encoder, second choice.
    pub libfdk_aac: bool,
    /// Text subtitle rendering (libass).
    pub subtitles: bool,
    /// HDR colour conversion (zimg).
    pub zscale: bool,
    /// HDR tone mapping.
    pub tonemap: bool,
    /// Bitmap subtitle drawing.
    pub overlay: bool,
    /// The SoX resampler.
    pub soxr: bool,
}

impl Capabilities {
    /// Asks FFmpeg. A listing that can't be read counts as offering nothing.
    pub fn detect(tools: &Tools) -> Self {
        let listing = |flag| {
            tools
                .ffmpeg_output(&["-hide_banner", flag])
                .unwrap_or_default()
        };
        Self::from_listings(
            &listing("-encoders"),
            &listing("-filters"),
            &listing("-version"),
        )
    }

    fn from_listings(encoders: &str, filters: &str, version: &str) -> Self {
        let encoder = |name| lists_feature(encoders, name);
        let filter = |name| lists_feature(filters, name);
        Self {
            aac_at: encoder("aac_at"),
            libfdk_aac: encoder("libfdk_aac"),
            subtitles: filter("subtitles"),
            zscale: filter("zscale"),
            tonemap: filter("tonemap"),
            overlay: filter("overlay"),
            soxr: version.contains("--enable-libsoxr"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_encoders_filters_and_build_flags() {
        let caps = Capabilities::from_listings(
            " A....D libfdk_aac  Fraunhofer FDK AAC\n",
            " ... subtitles  V->V  Render text subtitles\n TS. overlay  VV->V  Overlay\n",
            "ffmpeg version 9\nconfiguration: --enable-gpl --enable-libsoxr\n",
        );
        assert_eq!(
            caps,
            Capabilities {
                libfdk_aac: true,
                subtitles: true,
                overlay: true,
                soxr: true,
                ..Capabilities::default()
            }
        );
        assert_eq!(
            Capabilities::from_listings("", "", ""),
            Capabilities::default()
        );
    }
}
