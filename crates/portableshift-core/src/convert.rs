//! Converting one file from start to finish, shared by every front end.

use std::fs;
use std::path::{Path, PathBuf};

use crate::encode::{CancelToken, Engine};
use crate::plan::{Plan, Settings, plan_for, sidecar_subtitle};
use crate::probe::probe;
use crate::publish::{Transfer, move_file, publish, replace_file};
use crate::scratch::{self, Scratch};
use crate::tracks::{Choices, Tracks, tracks};
use crate::{Error, Result};

/// Where results go.
#[derive(Clone, Debug)]
pub struct Destination {
    /// Folder that receives `VIDEO` and `MUSIC`.
    pub root: PathBuf,
    /// Encode in the computer's temporary folder and copy the result over, to
    /// spare a slow and wear-prone Memory Stick.
    pub stage_locally: bool,
}

/// A published result.
#[derive(Clone, Debug)]
pub struct Converted {
    /// The new media file.
    pub path: PathBuf,
    /// The plan that produced it.
    pub plan: Plan,
}

impl Engine {
    /// The audio and subtitle tracks `file` offers.
    pub fn tracks(&self, file: &Path) -> Result<Tracks> {
        if !file.is_file() {
            return Err(Error::FileNotFound);
        }
        Ok(tracks(&probe(&self.tools, file)?, &self.context.caps))
    }

    /// Probes, plans, encodes, validates and publishes `file`.
    pub fn convert(
        &self,
        file: &Path,
        settings: Settings,
        choices: &Choices,
        destination: &Destination,
        progress: &mut dyn FnMut(f64),
        cancel: &CancelToken,
    ) -> Result<Converted> {
        cancel.check()?;
        if !file.is_file() {
            return Err(Error::FileNotFound);
        }
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let report = probe(&self.tools, file)?;
        let plan = plan_for(
            &report,
            &name,
            &settings,
            &self.context.caps,
            sidecar_subtitle(file),
            choices,
        )?;
        let folder = destination.root.join(plan.folder());
        fs::create_dir_all(&folder)?;
        scratch::sweep(&folder);
        // Removed, with anything left in it, when dropped.
        let (work, transfer): (_, Transfer) = if destination.stage_locally {
            (Scratch::new_in(&std::env::temp_dir())?, move_file)
        } else {
            (Scratch::new_in(&folder)?, replace_file)
        };
        let temp = work.path().join(format!("pending{}", plan.extension()));
        self.encode(file, &temp, &plan, progress, cancel)?;
        cancel.check()?;
        let path = publish(&temp, &folder, &name, plan.extension(), transfer)?;
        Ok(Converted { path, plan })
    }
}
