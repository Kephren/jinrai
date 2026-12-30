use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    println!("cargo:rerun-if-env-changed=JINRAI_RELEASE_TAG");
    println!("cargo:rerun-if-env-changed=JINRAI_BUILD_DATE");
    println!("cargo:rerun-if-changed=../../Cargo.toml");

    let pkg_ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.3.1".to_string());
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
            format!("jinrai-v{pkg_ver}-{date}")
        });

    println!("cargo:rustc-env=JINRAI_BUILD_VERSION={release_tag}");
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
