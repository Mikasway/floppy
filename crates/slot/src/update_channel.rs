//! The test channel. A test version is a Floppy release marked "pre-release" on GitHub, which
//! `releases/latest` never names: only a console with Test Versions on reads the list that does.
//! Turned off again, the last stable version is offered even when its number is smaller.

use std::path::Path;

use crate::update::{card_fail, newer, parse_floppy, plain, Device, Kind, Release, Running, UpdateFail};
use crate::update::{parts, FLOPPY_RELEASES};

/// Ten releases are some fifty kilobytes: the newest test version is among them.
pub const RELEASES_LIST: &str =
    "https://api.github.com/repos/Mikasway/floppy/releases?per_page=10";

/// The last stable version that does not know a protected state: it deletes them as any other.
const LAST_WITHOUT_PROTECTION: &str = "3.0.4";

impl Release {
    /// Installing it puts an older Floppy in place of the running one.
    pub fn returns(&self) -> bool {
        self.kind == Kind::Slot && newer(&self.running, &self.version)
    }

    /// What it is, its version and what it makes the console download.
    pub fn summary(&self) -> String {
        let name = match self.kind {
            Kind::BaseOs => "BaseOS",
            Kind::Slot if self.test => "Test version",
            Kind::Slot if self.returns() => "Stable version",
            Kind::Slot => "Floppy",
        };
        format!("{name} {}, {} MB", self.version, self.size.div_ceil(1_000_000))
    }
}

/// The number of the newest test version in GitHub's list of releases.
pub fn newest_test(json: &str) -> Result<Option<String>, UpdateFail> {
    let list: serde_json::Value = serde_json::from_str(json).map_err(|_| UpdateFail::Bad)?;
    let list = list.as_array().ok_or(UpdateFail::Bad)?;
    Ok(list
        .iter()
        .filter(|r| r["prerelease"] == true && r["draft"] == false)
        .filter_map(|r| r["tag_name"].as_str()?.strip_prefix('v'))
        .filter(|v| plain(v))
        .max_by_key(|v| parts(v))
        .map(str::to_string))
}

/// The test version to offer in place of `stable`. One that did not start here is not offered
/// again, nor an older one in its place. Its own versions.json is read as a stable one's is.
pub fn test_offer(
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
    device: Device,
    stable: Option<&Release>,
    running: &Running,
) -> Result<Option<Release>, UpdateFail> {
    if device != Device::H700 {
        return Ok(None);
    }
    let mut text = |url: &str| String::from_utf8(fetch(url)?).map_err(|_| UpdateFail::Bad);
    let Some(version) = newest_test(&text(RELEASES_LIST)?)? else {
        return Ok(None);
    };
    if !newer(&version, running.slot)
        || running.rejected == Some(version.as_str())
        || stable.is_some_and(|s| !newer(&version, &s.version))
    {
        return Ok(None);
    }
    let home = format!("{FLOPPY_RELEASES}/v{version}/");
    let release = parse_floppy(&text(&format!("{home}versions.json"))?, device)?;
    if release.version != version || !release.url.starts_with(&home) {
        return Err(UpdateFail::Bad);
    }
    Ok(Some(Release {
        running: running.slot.to_string(),
        test: true,
        ..release
    }))
}

/// Copies what an older version would take off the card, before it is put in. Nothing to do for
/// a version that is not older.
pub(crate) fn keep_before_return(root: &Path, release: &Release) -> Result<(), UpdateFail> {
    if !release.returns() {
        return Ok(());
    }
    let states = !newer(&release.version, LAST_WITHOUT_PROTECTION);
    slot_store::keep_before_return(root, states)
        .map(|_| ())
        .map_err(card_fail)
}
