//! Optional FFmpeg features that improve quality when the build has them.
//! Ports `capabilities()`.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::process;
use crate::tools::{Tools, lists_feature};

/// What the FFmpeg build offers beyond the required features.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Capabilities {
    /// Apple's AAC encoder, preferred over FFmpeg's own.
    pub aac_at: bool,
    /// Fraunhofer AAC encoder, second choice.
    pub libfdk_aac: bool,
    /// JPEG encoder for thumbnails and cover art.
    pub mjpeg: bool,
    /// Text subtitle rendering (libass).
    pub subtitles: bool,
    /// HDR colour conversion (zimg).
    pub zscale: bool,
    /// HDR tone mapping.
    pub tonemap: bool,
    /// Bitmap subtitle drawing.
    pub overlay: bool,
    /// Representative frame selection.
    pub thumbnail: bool,
    /// The SoX resampler.
    pub soxr: bool,
}

impl Capabilities {
    /// Asks FFmpeg. A listing that can't be read counts as offering nothing.
    pub fn detect(tools: &Tools) -> Self {
        let listing = |flag: &str| {
            let mut command = process::command(&tools.ffmpeg);
            command.args(["-hide_banner", flag]);
            process::run("ffmpeg", command, Duration::from_secs(15))
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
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
            mjpeg: encoder("mjpeg"),
            subtitles: filter("subtitles"),
            zscale: filter("zscale"),
            tonemap: filter("tonemap"),
            overlay: filter("overlay"),
            thumbnail: filter("thumbnail"),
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
            " A....D libfdk_aac  Fraunhofer FDK AAC\n V....D mjpeg  MJPEG\n",
            " ... subtitles  V->V  Render text subtitles\n TS. overlay  VV->V  Overlay\n",
            "ffmpeg version 9\nconfiguration: --enable-gpl --enable-libsoxr\n",
        );
        assert_eq!(
            caps,
            Capabilities {
                libfdk_aac: true,
                mjpeg: true,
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
