//! Framework-independent core of PocketShift.
//!
//! Everything a front end (command line or GUI) needs that does not depend on
//! how it is presented. The behaviour mirrors the Python implementation
//! (`media.py`); where a module ports a Python function, its documentation says
//! which one.
//!
//! | Module | Contents |
//! |---|---|
//! | [`tools`] | Locating FFmpeg/ffprobe and checking the required features |
//! | [`caps`] | Optional FFmpeg features |
//! | [`probe`] | Running ffprobe with restricted inputs, and its JSON model |
//! | [`info`] | The plan-relevant summary of one input file |
//! | [`h264`] | H.264 sequence parameter set parsing |
//! | [`profile`] | The PSP profile constants |
//! | [`plan`] | Choosing tracks and deciding what to copy or encode |
//! | [`filters`], [`command`] | FFmpeg filter graphs and argument lists |
//! | [`encode`], [`validate`] | Running FFmpeg and checking the result |
//! | [`publish`], [`convert`] | Naming and moving results; one file end to end |
//! | [`scan`] | Collecting input files |
//! | [`tracks`] | The audio and subtitle tracks to choose from |
//! | [`series`] | Subtitle files, matched by episode |
//! | [`charset`] | Converting subtitle files to UTF-8 |
//! | [`ass`], [`fonts`] | Subtitle size and fonts |
//! | [`naming`] | FAT-safe output names |
//! | [`framerate`] | Mapping source frame rates to PSP cadences |
//! | [`device`] | Finding mounted PSP storage |

pub mod ass;
pub mod caps;
pub mod charset;
pub mod command;
pub mod convert;
pub mod device;
pub mod encode;
mod error;
pub mod filters;
pub mod fonts;
pub mod framerate;
pub mod h264;
pub mod info;
pub mod naming;
pub mod plan;
pub mod probe;
mod process;
pub mod profile;
pub mod publish;
pub mod scan;
pub mod series;
pub mod tools;
pub mod tracks;
pub mod validate;

pub use error::{Error, Result};
