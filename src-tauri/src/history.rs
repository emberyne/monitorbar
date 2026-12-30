//! Persisted 24 h history at one sample per minute.
//!
//! The live 10-minute trend lives in the frontend at full refresh rate. This
//! module keeps the long view: one row per wall-clock minute (last write wins),
//! trimmed to 24 h and flushed to disk when a minute closes.

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::log;

const KEEP_SECS: u64 = 24 * 60 * 60;
const MAX_POINTS: usize = 24 * 60 + 5;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HistSample {
    /// epoch seconds, rounded down to the minute
    pub t: u64,
    pub cpu: Option<f32>,
    pub mem: Option<f32>,
    pub gpu: Option<f32>,
    /// CPU temperature (°C)
    pub tc: Option<f32>,
    /// GPU temperature (°C)
    pub tg: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub samples: Vec<HistSample>,
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn path() -> Option<PathBuf> {
    crate::cfg_dir().map(|d| d.join("history.json"))
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn merge(dst: &mut Option<f32>, v: Option<f32>) {
    if let Some(x) = v {
        if x.is_finite() {
            *dst = Some(round1(x));
        }
    }
}

impl History {
    pub fn load() -> Self {
        let Some(p) = path() else {
            return Self::default();
        };
        let Ok(meta) = fs::metadata(&p) else {
            return Self::default();
        };
        // a legitimate file is ~100 KB; never parse an absurd one
        if meta.len() > 2 * 1024 * 1024 {
            log("history file too large, starting empty");
            let bad = p.with_extension("bad.json");
            let _ = fs::remove_file(&bad);
            let _ = fs::rename(&p, &bad);
            return Self::default();
        }
        let Ok(text) = fs::read_to_string(&p) else {
            return Self::default();
        };
        match serde_json::from_str::<History>(&text) {
            Ok(mut h) => {
                h.samples.sort_by_key(|s| s.t);
                h.prune(epoch_secs());
                log(&format!("history loaded: {} points", h.samples.len()));
                h
            }
            Err(e) => {
                log(&format!("history corrupt ({e}), starting empty"));
                let bad = p.with_extension("bad.json");
                // rename fails on Windows when the destination exists
                let _ = fs::remove_file(&bad);
                let _ = fs::rename(&p, &bad);
                Self::default()
            }
        }
    }

    /// Record one reading. All readings inside the same minute overwrite the
    /// same row, so the stored value is the latest of that minute. Returns true
    /// when a new minute row was created (the caller should then flush to disk).
    pub fn record(
        &mut self,
        cpu: Option<f32>,
        mem: Option<f32>,
        gpu: Option<f32>,
        tc: Option<f32>,
        tg: Option<f32>,
    ) -> bool {
        let now = epoch_secs();
        let minute = now - now % 60;
        if let Some(last) = self.samples.last_mut() {
            if last.t == minute {
                merge(&mut last.cpu, cpu);
                merge(&mut last.mem, mem);
                merge(&mut last.gpu, gpu);
                merge(&mut last.tc, tc);
                merge(&mut last.tg, tg);
                return false;
            }
            if last.t > minute {
                // clock went backwards; ignore this reading rather than
                // corrupting the running order
                return false;
            }
        }
        let mut s = HistSample {
            t: minute,
            ..Default::default()
        };
        merge(&mut s.cpu, cpu);
        merge(&mut s.mem, mem);
        merge(&mut s.gpu, gpu);
        merge(&mut s.tc, tc);
        merge(&mut s.tg, tg);
        self.samples.push(s);
        self.prune(now);
        true
    }

    pub fn prune(&mut self, now: u64) {
        let cut = now.saturating_sub(KEEP_SECS);
        self.samples.retain(|s| s.t >= cut);
        if self.samples.len() > MAX_POINTS {
            let drop = self.samples.len() - MAX_POINTS;
            self.samples.drain(0..drop);
        }
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let Some(dir) = p.parent() else { return };
        let _ = fs::create_dir_all(dir);
        let Ok(text) = serde_json::to_string(self) else {
            return;
        };
        let tmp = p.with_extension("json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &p);
        }
    }
}
