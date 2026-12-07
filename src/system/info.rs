//! Versions of the system that matter on a node: kernel, architecture, the
//! last apt upgrade and the installed Tor, SSH and glibc, read from the
//! package database of Debian-based systems.

use std::path::Path;
use std::time::SystemTime;

/// Package database of dpkg.
pub const DPKG_STATUS: &str = "/var/lib/dpkg/status";

/// Log of apt, rotated every month.
pub const APT_HISTORY: &str = "/var/log/apt/history.log";

/// Packages whose version is shown, the first installed of each list.
pub const TOR: [&str; 1] = ["tor"];
pub const SSH: [&str; 2] = ["openssh-server", "openssh-client"];
pub const GLIBC: [&str; 1] = ["libc6"];

/// The version of a package: `None` without a package database (not a
/// Debian-based system), `Some(None)` when it is not installed.
pub type Package = Option<Option<String>>;

/// What the System Info panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SysInfo {
    /// Like `x86_64`.
    pub arch: String,
    /// Like `6.8.0-151-generic`; empty when unknown.
    pub kernel: String,
    /// Day of the last apt upgrade, `DD/MM/YY`.
    pub upgraded: Option<String>,
    pub tor: Package,
    pub ssh: Package,
    pub glibc: Package,
}

/// The day of the last upgrade in an apt history log, `DD/MM/YY`: the
/// `Start-Date` of the last entry that upgraded packages.
pub fn last_upgrade(history: &str) -> Option<String> {
    let mut start = None;
    let mut last = None;
    for line in history.lines() {
        if let Some(date) = line.strip_prefix("Start-Date:") {
            start = date.split_whitespace().next();
        } else if line.starts_with("Upgrade:") {
            last = start;
        }
    }
    let mut parts = last?.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let year = year.get(2..4)?;
    Some(format!("{day}/{month}/{year}"))
}

/// The version of the first package of `packages` installed according to
/// the dpkg `status` file, as [`upstream`]; packages removed but with
/// their configuration left are not installed.
pub fn dpkg_version(status: &str, packages: &[&str]) -> Option<String> {
    let mut installed: Vec<(&str, &str)> = Vec::new();
    for entry in status.split("\n\n") {
        let field = |name: &str| {
            entry
                .lines()
                .find_map(|l| l.strip_prefix(name))
                .map(str::trim)
        };
        if let (Some(package), Some("install ok installed"), Some(version)) =
            (field("Package:"), field("Status:"), field("Version:"))
        {
            installed.push((package, version));
        }
    }
    packages.iter().find_map(|wanted| {
        installed
            .iter()
            .find(|(package, _)| package == wanted)
            .map(|(_, version)| upstream(version).to_owned())
    })
}

/// A Debian version without its epoch and Debian revision:
/// `1:9.6p1-3ubuntu13.20` → `9.6p1`.
pub fn upstream(version: &str) -> &str {
    let version = version.split_once(':').map_or(version, |(_, v)| v);
    version.rsplit_once('-').map_or(version, |(v, _)| v)
}

/// The modification time of `path`, `None` if it cannot be read.
pub fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Reads the package versions and the last upgrade, again only when the
/// files changed: the dpkg status file is several megabytes.
#[derive(Debug, Default)]
pub struct PackageReader {
    stamps: (Option<SystemTime>, Option<SystemTime>),
    read: Option<(Option<String>, Package, Package, Package)>,
}

impl PackageReader {
    /// The last upgrade and the versions of Tor, SSH and glibc.
    pub fn read(&mut self) -> (Option<String>, Package, Package, Package) {
        let status_path = Path::new(DPKG_STATUS);
        let stamps = (modified(status_path), modified(Path::new(APT_HISTORY)));
        if stamps != self.stamps || self.read.is_none() {
            self.stamps = stamps;
            let status = std::fs::read_to_string(status_path).ok();
            let history = std::fs::read_to_string(APT_HISTORY).unwrap_or_default();
            // Without an upgrade in this month's log, the last change of the
            // packages.
            let upgraded = last_upgrade(&history).or_else(|| {
                let secs = stamps.0?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
                Some(crate::util::human::human_date(secs.as_secs()))
            });
            let version = |packages: &[&str]| {
                status
                    .as_deref()
                    .map(|status| dpkg_version(status, packages))
            };
            self.read = Some((upgraded, version(&TOR), version(&SSH), version(&GLIBC)));
        }
        self.read.clone().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "\
Package: libssl3
Status: deinstall ok config-files
Version: 3.0.2-0ubuntu1.18

Package: openssh-client
Status: install ok installed
Version: 1:9.6p1-3ubuntu13.20

Package: tor
Status: install ok installed
Priority: optional
Version: 0.4.9.11-0ubuntu0.24.04.1
Description: anonymizing overlay network
 continued description
";

    #[test]
    fn versions_of_installed_packages_only() {
        assert_eq!(dpkg_version(STATUS, &TOR).as_deref(), Some("0.4.9.11"));
        // The client when there is no server.
        assert_eq!(dpkg_version(STATUS, &SSH).as_deref(), Some("9.6p1"));
        // Removed, with only its configuration left.
        assert_eq!(dpkg_version(STATUS, &["libssl3"]), None);
        assert_eq!(dpkg_version(STATUS, &GLIBC), None);
        assert_eq!(dpkg_version("", &TOR), None);
    }

    #[test]
    fn upstream_drops_epoch_and_debian_revision() {
        assert_eq!(upstream("1:9.6p1-3ubuntu13.20"), "9.6p1");
        assert_eq!(upstream("2.39-0ubuntu8.12"), "2.39");
        assert_eq!(upstream("1.2.3"), "1.2.3");
        // Only the last dash starts the revision.
        assert_eq!(upstream("1.0-rc1-2"), "1.0-rc1");
    }

    #[test]
    fn the_last_entry_that_upgraded_packages() {
        let history = "\
Start-Date: 2026-11-28  10:00:01
Commandline: apt upgrade
Upgrade: tor:amd64 (0.4.9.10, 0.4.9.11)
End-Date: 2026-11-28  10:00:09

Start-Date: 2026-12-01  22:38:21
Commandline: apt install htop
Install: htop:amd64 (3.3.0-4)
End-Date: 2026-12-01  22:38:22
";
        assert_eq!(last_upgrade(history).as_deref(), Some("28/11/26"));
        assert_eq!(last_upgrade("Start-Date: 2026-12-01  22:38:21\n"), None);
        assert_eq!(last_upgrade(""), None);
    }
}
