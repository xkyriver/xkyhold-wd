//! New versions (docs/UPDATES.md in the XkyHold-lx repository, 4). The window
//! looks at most once a day for `latest.json` in the latest GitHub release
//! and tells the person; the scheduled pass never looks. Nothing is
//! downloaded or installed from here: the button opens the release page.
//!
//! The request carries no identifier: it downloads one public file.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use xkyhold_core::time::{now_iso, now_ms, parse_iso};
use xkyhold_core::{Error, Result};

use crate::settings::Settings;

/// This program's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Where releases are published; the only pages the window opens for them.
pub const RELEASES: &str = "https://github.com/xkyriver/xkyhold-wd/releases/";
const LATEST_URL: &str =
    "https://github.com/xkyriver/xkyhold-wd/releases/latest/download/latest.json";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// `latest.json` is a few kilobytes; anything bigger is not it.
const MAX_LATEST: u64 = 256 * 1024;

/// `latest.json` as published with each release (scripts/latest_json.py).
#[derive(Debug, Clone, Deserialize)]
pub struct Latest {
    pub version: String,
    /// This version and the ones before it, newest first.
    #[serde(default)]
    pub releases: Vec<ReleaseRef>,
    pub page: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseRef {
    pub version: String,
    #[serde(default)]
    pub importance: String,
    #[serde(default)]
    pub why: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: BTreeMap<String, String>,
}

/// A newer version, as kept in the settings and shown by the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Available {
    pub version: String,
    /// The release page; always under [`RELEASES`].
    pub page: String,
    /// Every version this computer does not have yet, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<ReleaseNote>,
}

/// What one version brings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseNote {
    pub version: String,
    /// `normal`, `recommended` or `important`.
    pub importance: String,
    #[serde(default)]
    pub why_en: String,
    #[serde(default)]
    pub why_pt: String,
    #[serde(default)]
    pub notes_en: String,
    #[serde(default)]
    pub notes_pt: String,
}

/// `major.minor.patch`, with an optional leading `v`. Pre-releases and
/// anything else are not versions the window announces.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

/// Is `candidate` a version above `current`? Never a step back.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(c), Some(i)) => c > i,
        _ => false,
    }
}

impl Latest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).map_err(|e| Error::Format(format!("latest.json: {e}")))
    }

    fn available(&self) -> Available {
        // A page anywhere else is not followed: the release list instead.
        let page = if self.page.starts_with(RELEASES) {
            self.page.clone()
        } else {
            format!("{RELEASES}latest")
        };
        let of = |texts: &BTreeMap<String, String>, lang: &str| {
            texts.get(lang).cloned().unwrap_or_default()
        };
        let releases = self
            .releases
            .iter()
            .filter(|r| is_newer(&r.version, CURRENT))
            .map(|r| ReleaseNote {
                version: r.version.clone(),
                importance: match r.importance.as_str() {
                    known @ ("recommended" | "important") => known.into(),
                    _ => "normal".into(),
                },
                why_en: of(&r.why, "en"),
                why_pt: of(&r.why, "pt-PT"),
                notes_en: of(&r.notes, "en"),
                notes_pt: of(&r.notes, "pt-PT"),
            });
        Available {
            version: self.version.clone(),
            page,
            releases: releases.collect(),
        }
    }
}

/// Where `latest.json` is read. Development builds may point elsewhere,
/// for testing with a file served on this computer.
fn latest_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("XKYHOLD_WD_UPDATE_URL") {
        return url;
    }
    LATEST_URL.to_owned()
}

/// Downloads `latest.json`, following GitHub's redirect.
fn fetch_latest() -> Result<Latest> {
    let failed = |e: ureq::Error| Error::Usage(format!("update check: {e}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(format!("xkyhold-wd/{CURRENT}"))
        .build()
        .into();
    let mut response = agent.get(latest_url()).call().map_err(failed)?;
    let json = response
        .body_mut()
        .with_config()
        .limit(MAX_LATEST)
        .read_to_vec()
        .map_err(failed)?;
    Latest::parse(&json)
}

/// What to show now: the version found, unless it is not newer than this
/// one (an update already installed) or was set aside.
pub fn shown(settings: &Settings) -> Option<Available> {
    let mut found = settings.update_latest.clone()?;
    // Found by an older version of the app: some may be installed by now.
    found.releases.retain(|r| is_newer(&r.version, CURRENT));
    (is_newer(&found.version, CURRENT)
        && settings.update_skipped.as_deref() != Some(found.version.as_str()))
    .then_some(found)
}

/// Is a look due? Once a day, when switched on.
pub fn due(settings: &Settings, now: i64) -> bool {
    settings.check_updates
        && settings
            .update_checked
            .as_deref()
            .and_then(parse_iso)
            .is_none_or(|last| now - last >= DAY_MS)
}

/// Looks for a new version if one is due (or `now`, from Settings), keeps
/// what it found and returns what to show. A failure keeps the last answer.
pub fn check(force: bool) -> Result<Option<Available>> {
    let settings = Settings::load()?;
    if !force && !due(&settings, now_ms()) {
        return Ok(shown(&settings));
    }
    let latest = fetch_latest()?;
    let found = is_newer(&latest.version, CURRENT).then(|| latest.available());
    let settings = Settings::update(|s| {
        s.update_checked = Some(now_iso());
        s.update_latest = found.clone();
        // Asked for in Settings: show it even if set aside before.
        if force {
            s.update_skipped = None;
        }
        Ok(())
    })?;
    Ok(shown(&settings))
}

/// "Not now": this version is not shown again; the next one is.
pub fn skip(version: &str) -> Result<()> {
    Settings::update(|s| {
        s.update_skipped = Some(version.to_owned());
        Ok(())
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_only_go_up() {
        assert!(is_newer("1.0.2", "1.0.1"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(!is_newer("1.0.1", "1.0.1"));
        assert!(!is_newer("1.0.0", "1.0.1"), "never a step back");
        assert!(!is_newer("1.1.0-rc1", "1.0.0"), "no pre-releases");
        assert!(!is_newer("1.1", "1.0.0"));
        assert!(!is_newer("garbage", "1.0.0"));
    }

    #[test]
    fn latest_json_is_read_and_its_page_kept_on_github() {
        let text = br#"{"version":"1.1.0","date":"2026-11-20T10:00:00Z",
            "page":"https://github.com/xkyriver/xkyhold-wd/releases/tag/v1.1.0"}"#;
        let latest = Latest::parse(text).unwrap();
        assert_eq!(latest.available().version, "1.1.0");
        assert!(latest.available().page.ends_with("/tag/v1.1.0"));
        let elsewhere = Latest {
            page: "https://evil.example/".into(),
            ..latest
        };
        assert_eq!(elsewhere.available().page, format!("{RELEASES}latest"));
        assert!(Latest::parse(b"<html>").is_err());
    }

    #[test]
    fn versions_skipped_are_told_and_installed_ones_are_not() {
        let text = format!(
            r#"{{"version":"99.2.0","page":"p","releases":[
            {{"version":"99.2.0","importance":"normal","notes":{{"en":"- New","pt-PT":"- Novo"}}}},
            {{"version":"99.1.0","importance":"important","why":{{"en":"Loss","pt-PT":"Perda"}}}},
            {{"version":"99.0.0","importance":"tomorrow's word"}},
            {{"version":"{CURRENT}","importance":"important"}}]}}"#
        );
        let found = Latest::parse(text.as_bytes()).unwrap().available();
        let told: Vec<_> = found
            .releases
            .iter()
            .map(|r| (r.version.as_str(), r.importance.as_str()))
            .collect();
        assert_eq!(
            told,
            [
                ("99.2.0", "normal"),
                ("99.1.0", "important"),
                ("99.0.0", "normal")
            ]
        );
        assert_eq!(
            (
                found.releases[1].why_pt.as_str(),
                found.releases[0].notes_en.as_str()
            ),
            ("Perda", "- New")
        );
        // It survives the settings file, and what is installed meanwhile goes.
        let mut settings = Settings {
            update_latest: Some(found),
            ..Settings::default()
        };
        settings.update_latest.as_mut().unwrap().releases[2].version = CURRENT.into();
        let kept: Settings = toml::from_str(&toml::to_string(&settings).unwrap()).unwrap();
        assert_eq!(kept, settings);
        assert_eq!(shown(&kept).unwrap().releases.len(), 2);
    }

    #[test]
    fn shown_once_a_day_and_never_when_set_aside() {
        let now = parse_iso("2026-11-15T12:00:00.000Z").unwrap();
        let mut s = Settings::default();
        assert!(due(&s, now));
        s.update_checked = Some(xkyhold_core::time::iso(now - 2 * 60 * 60 * 1000));
        assert!(!due(&s, now));
        s.update_checked = Some(xkyhold_core::time::iso(now - DAY_MS));
        assert!(due(&s, now));
        s.check_updates = false;
        assert!(!due(&s, now));

        let found = Available {
            version: "99.0.0".into(),
            page: RELEASES.into(),
            releases: Vec::new(),
        };
        s.update_latest = Some(found.clone());
        assert_eq!(shown(&s), Some(found));
        s.update_skipped = Some("99.0.0".into());
        assert_eq!(shown(&s), None);
        s.update_latest = Some(Available {
            version: CURRENT.into(),
            ..s.update_latest.clone().unwrap()
        });
        s.update_skipped = None;
        assert_eq!(shown(&s), None, "already installed");
    }
}
