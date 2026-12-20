use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    println!("cargo:rerun-if-env-changed=JINRAI_RELEASE_TAG");
    println!("cargo:rerun-if-env-changed=JINRAI_BUILD_DATE");
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs/heads");

    let pkg_ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.16.1".to_string());
    let release_tag = std::env::var("JINRAI_RELEASE_TAG")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let date = std::env::var("JINRAI_BUILD_DATE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(utc_today_ymd);
            let version = resolve_monotonic_version(&pkg_ver);
            format!("jinrai-v{version}-{date}")
        });

    println!("cargo:rustc-env=JINRAI_BUILD_VERSION={release_tag}");
}

/// Computes `MAJOR.MINOR.<monotonic_build>` where `<monotonic_build>` is taken from
/// `git rev-list --count HEAD` (always >= 1, never resets to 0 across phases) and falls
/// back to Cargo.toml's patch number when building outside a git checkout.
fn resolve_monotonic_version(pkg_ver: &str) -> String {
    let parts: Vec<&str> = pkg_ver.split('.').collect();
    if parts.len() != 3 {
        return pkg_ver.to_string();
    }
    let pkg_build: u64 = parts[2].parse().unwrap_or(1).max(1);
    let git_build = Command::new("git")
        .args(["rev-list", "--count", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0);

    let effective_build = git_build.map_or(pkg_build, |g| g.max(pkg_build));
    format!("{}.{}.{}", parts[0], parts[1], effective_build)
}

/// Converts Unix epoch seconds to `YYYY-MM-DD` (UTC) using Howard Hinnant's civil-from-days algorithm.
fn utc_today_ymd() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}
