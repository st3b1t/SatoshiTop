//! Records the commit `satop` is built from, as `SATOP_COMMIT`: the short hash
//! from git, or from `GITHUB_SHA` where git is missing (the build containers
//! of the release workflow), or `unknown`.

use std::process::Command;

fn main() {
    let from_git = Command::new("git")
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|hash| hash.trim().to_owned())
        .filter(|hash| !hash.is_empty());
    let from_ci = || {
        std::env::var("GITHUB_SHA")
            .ok()
            .filter(|sha| !sha.is_empty())
            .map(|sha| sha.chars().take(7).collect())
    };
    let commit = from_git
        .or_else(from_ci)
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=SATOP_COMMIT={commit}");
    // Again after a commit or a checkout.
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads");
    println!("cargo:rerun-if-changed=.git/packed-refs");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
}
