//! Versions of the system that matter on a node: operating system, kernel,
//! the last apt upgrade and the installed Tor, SSH, glibc and OpenSSL, read from the
//! package database of Debian-based systems.

use std::path::Path;
use std::time::SystemTime;

/// Package database of dpkg.
pub const DPKG_STATUS: &str = "/var/lib/dpkg/status";

/// Log of apt, rotated every month.
pub const APT_HISTORY: &str = "/var/log/apt/history.log";

/// Identification of the operating system, then the fallback that
/// os-release(5) gives when the first is missing.
pub const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];

/// `ID VERSION_ID VERSION_CODENAME` of an os-release file, like
/// `Debian 12 Bookworm`: values unquoted, `ID` and `VERSION_CODENAME`
/// capitalized, a missing one left out; empty when all are.
pub fn os_name(os_release: &str) -> String {
    let value = |key: &str| {
        os_release.lines().find_map(|line| {
            let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value);
            Some(value.to_owned()).filter(|v| !v.is_empty())
        })
    };
    let capitalized = |key: &str| {
        value(key).map(|v| {
            let mut chars = v.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        })
    };
    [
        capitalized("ID"),
        value("VERSION_ID"),
        capitalized("VERSION_CODENAME"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// The version numbers at the start of a kernel release: `6.1.0-18` of
/// `6.1.0-18-amd64`, `6.6.31` of `6.6.31+rpt-rpi-v8`; the whole release
/// when it does not start with a number.
pub fn kernel_version(release: &str) -> String {
    let mut numbers = Vec::new();
    for part in release.split('-') {
        let end = part
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(part.len());
        if end > 0 {
            numbers.push(&part[..end]);
        }
        if end < part.len() || end == 0 {
            break;
        }
    }
    if numbers.is_empty() {
        release.to_owned()
    } else {
        numbers.join("-")
    }
}

/// Packages whose version is shown, the first installed of each list.
pub const TOR: [&str; 1] = ["tor"];
pub const SSH: [&str; 2] = ["openssh-server", "openssh-client"];
pub const GLIBC: [&str; 1] = ["libc6"];
/// `libssl3t64` since Debian 13 and Ubuntu 24.04, `libssl3` before.
pub const OPENSSL: [&str; 3] = ["libssl3t64", "libssl3", "openssl"];

/// The version of a package: `None` without a package database (not a
/// Debian-based system), `Some(None)` when it is not installed.
pub type Package = Option<Option<String>>;

/// What the System Info panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SysInfo {
    /// `ID VERSION_ID VERSION_CODENAME` from os-release, like
    /// `Debian 12 Bookworm`; empty when unknown.
    pub os: String,
    /// Version numbers only, like `6.8.0-151`; empty when unknown.
    pub kernel: String,
    /// Like `minibolt`; empty when unknown.
    pub hostname: String,
    /// Day of the last apt upgrade, `DD/MM/YYYY`.
    pub upgraded: Option<String>,
    pub tor: Package,
    pub ssh: Package,
    pub glibc: Package,
    pub openssl: Package,
}

/// The day of the last upgrade in an apt history log, `DD/MM/YYYY`: the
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
/// What [`PackageReader`] reads, as in [`SysInfo`].
#[derive(Debug, Clone, Default)]
pub struct Packages {
    pub upgraded: Option<String>,
    pub tor: Package,
    pub ssh: Package,
    pub glibc: Package,
    pub openssl: Package,
}

#[derive(Debug, Default)]
pub struct PackageReader {
    stamps: (Option<SystemTime>, Option<SystemTime>),
    read: Option<Packages>,
}

impl PackageReader {
    /// The last upgrade and the versions of the packages.
    pub fn read(&mut self) -> Packages {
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
                Some(crate::util::human::human_date_long(secs.as_secs()))
            });
            let version = |packages: &[&str]| {
                status
                    .as_deref()
                    .map(|status| dpkg_version(status, packages))
            };
            self.read = Some(Packages {
                upgraded,
                tor: version(&TOR),
                ssh: version(&SSH),
                glibc: version(&GLIBC),
                openssl: version(&OPENSSL),
            });
        }
        self.read.clone().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_version_keeps_only_the_numbers() {
        assert_eq!(kernel_version("6.1.0-18-amd64"), "6.1.0-18");
        assert_eq!(kernel_version("6.8.0-151-generic"), "6.8.0-151");
        assert_eq!(kernel_version("6.6.31+rpt-rpi-v8"), "6.6.31");
        assert_eq!(kernel_version("6.12.48"), "6.12.48");
        assert_eq!(kernel_version("custom"), "custom");
        assert_eq!(kernel_version(""), "");
    }

    #[test]
    fn os_name_is_id_version_id_then_codename() {
        let debian = "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\n\
                      NAME=\"Debian GNU/Linux\"\n\
                      VERSION_ID=\"12\"\n\
                      VERSION=\"12 (bookworm)\"\n\
                      VERSION_CODENAME=bookworm\n\
                      ID=debian\n";
        assert_eq!(os_name(debian), "Debian 12 Bookworm");
        let ubuntu = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\n\
                      VERSION=\"24.04.5 LTS (Noble Numbat)\"\nID=ubuntu\n\
                      ID_LIKE=debian\nVERSION_CODENAME=noble\n";
        assert_eq!(os_name(ubuntu), "Ubuntu 24.04 Noble");
        // Unquoted and single-quoted values; a missing one is left out.
        assert_eq!(os_name("NAME=Arch Linux\nID=arch\n"), "Arch");
        assert_eq!(
            os_name("ID='alpine'\nVERSION_ID='3.20.3'\n"),
            "Alpine 3.20.3"
        );
        assert_eq!(os_name(""), "");
    }

    const STATUS: &str = "\
Package: libssl3
Status: deinstall ok config-files
Version: 3.0.2-0ubuntu1.18

Package: libssl3t64
Status: install ok installed
Version: 3.0.13-0ubuntu3.5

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
        assert_eq!(dpkg_version(STATUS, &OPENSSL).as_deref(), Some("3.0.13"));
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
        assert_eq!(last_upgrade(history).as_deref(), Some("28/11/2026"));
        assert_eq!(last_upgrade("Start-Date: 2026-12-01  22:38:21\n"), None);
        assert_eq!(last_upgrade(""), None);
    }
}
