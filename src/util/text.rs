//! Formatting, version, URL and path-segment helpers.

use std::fmt::Write as _;

/// Deserialize a string-or-list field into a `Vec<String>`, dropping empty
/// entries. A single string becomes a one-entry list, so saved stores with
/// scalar `artist`/`artist_id` fields keep their data.
pub fn deserialize_string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }

    use serde::Deserialize as _;
    Ok(match Option::<OneOrMany>::deserialize(deserializer)? {
        Some(OneOrMany::One(value)) => (!value.is_empty()).then_some(value).into_iter().collect(),
        Some(OneOrMany::Many(values)) => values
            .into_iter()
            .filter(|value| !value.is_empty())
            .collect(),
        None => Vec::new(),
    })
}

/// Split an artist line typed into the Edit Track popup into its artists.
/// Commas and semicolons separate credits; surrounding whitespace is dropped.
pub fn split_artist_names(line: &str) -> Vec<String> {
    line.split([',', ';'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// Abbreviated count for display (1234 -> "1.2K"). Values that would round
/// up across a unit boundary (999 500 -> "1000.0K") step to the next unit
/// instead ("1.0M").
pub fn format_count(n: u64) -> String {
    const UNITS: [(u64, char); 4] = [
        (1_000_000_000_000, 'T'),
        (1_000_000_000, 'B'),
        (1_000_000, 'M'),
        (1_000, 'K'),
    ];
    let v = n as f64;
    let Some(mut i) = UNITS.iter().position(|&(u, _)| v >= u as f64) else {
        return n.to_string();
    };
    let mut scaled = v / UNITS[i].0 as f64;
    if scaled.round() >= 1000.0 {
        i = i.saturating_sub(1);
        scaled = v / UNITS[i].0 as f64;
    }
    format!("{scaled:.1}{}", UNITS[i].1)
}

/// Abbreviated byte size for display (binary units, so the numbers line up
/// with the MB-based cache cap: 1024 MB == "1.0 GB").
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")];
    let Some(&(unit, label)) = UNITS.iter().find(|&&(unit, _)| bytes >= unit) else {
        return format!("{bytes} B");
    };
    format!("{:.1} {label}", bytes as f64 / unit as f64)
}

pub fn format_duration(secs: u32) -> std::borrow::Cow<'static, str> {
    if secs > 0 {
        format!("{}:{:02}", secs / 60, secs % 60).into()
    } else {
        "--:--".into()
    }
}

/// Numeric dotted-version key (`2026.11.23.232746` → `[2026, 11, 23, 232746]`).
/// A leading `v` is ignored and non-numeric parts count as `0`, so tags,
/// `--version` output and release directory names compare with one rule.
pub fn version_key(version: &str) -> Vec<u64> {
    version
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Whether `latest` is strictly newer than `current`.
pub fn version_gt(latest: &str, current: &str) -> bool {
    version_key(latest) > version_key(current)
}

/// Percent-encode a string for use in a URL query. Keeps the RFC 3986
/// unreserved set as-is, maps spaces to `+`, and percent-encodes everything
/// else (including `+`, `&`, `#`, `=`, and multi-byte UTF-8).
pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push('+'),
            '+' => out.push_str("%2B"),
            '&' => out.push_str("%26"),
            '#' => out.push_str("%23"),
            '=' => out.push_str("%3D"),
            c if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '~' => {
                out.push(c);
            }
            c => {
                for b in c.to_string().into_bytes() {
                    let _ = std::write!(out, "%{b:02X}");
                }
            }
        }
    }
    out
}

/// Hand `url` to the desktop's default handler (`xdg-open`/`open`/`start`).
/// The opener is spawned and not waited on — it exits once the browser has the
/// URL — so this reports only whether the launcher itself could start.
pub fn open_external(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", ""]);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    cmd.arg(url).spawn().map(|_| ())
}

/// A provider id made safe to use as one path segment (stream-cache files,
/// download names). Everything outside the portable filename alphabet is
/// percent-encoded, so object keys containing `/`, `..`, `:` or control
/// characters cannot escape their directory.
pub fn file_segment(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.') {
            out.push(byte as char);
        } else {
            let _ = std::write!(out, "%{byte:02X}");
        }
    }
    out
}
