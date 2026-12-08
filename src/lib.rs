#![forbid(unsafe_code)]
//! SigmaOS-artwork — desktop artwork inventory.
//!
//! Scans wallpaper/background directories, classifies images
//! by resolution, detects the current wallpaper via gsettings,
//! and reports coverage (e.g. per-resolution availability).

use std::path::{Path, PathBuf};

/// An image asset.
#[derive(Debug, Clone, PartialEq)]
pub struct Artwork {
    pub path: PathBuf,
    pub kind: ArtKind,
    pub resolution: Option<(u32, u32)>, // parsed from WxH in name if present
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    Wallpaper,
    Icon,
    Cursor,
    Other,
}

/// Image extensions we recognize.
pub const IMG_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "svg", "bmp", "gif"];

/// Classify by directory context.
pub fn classify_dir(dir: &Path) -> ArtKind {
    let s = dir.display().to_string();
    if s.contains("background") || s.contains("wallpaper") {
        ArtKind::Wallpaper
    } else if s.contains("icons") {
        ArtKind::Icon
    } else if s.contains("cursors") {
        ArtKind::Cursor
    } else {
        ArtKind::Other
    }
}

/// Is this file an image we track?
pub fn is_image(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| IMG_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Extract WxH resolution from filename (e.g. "wallpaper-1920x1080.png").
pub fn parse_resolution(name: &str) -> Option<(u32, u32)> {
    let bytes = name.as_bytes();
    for i in 0..bytes.len().saturating_sub(8) {
        if bytes[i].is_ascii_digit() {
            // try parse "<digits>x<digits>"
            let rest = &name[i..];
            let mut it = rest.split('x');
            if let (Some(w), Some(h)) = (it.next(), it.next()) {
                let w_digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
                let h_digits: String = h.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !w_digits.is_empty()
                    && !h_digits.is_empty()
                    && w_digits.len() + h_digits.len() >= 7
                {
                    if let (Ok(w), Ok(h)) = (w_digits.parse(), h_digits.parse()) {
                        if w >= 640 && h >= 480 {
                            return Some((w, h));
                        }
                    }
                }
            }
        }
    }
    None
}

/// Scan a directory (non-recursive) for images.
pub fn scan_dir(dir: &Path, kind: ArtKind) -> Vec<Artwork> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if is_image(&name) {
            out.push(Artwork {
                path: p,
                kind,
                resolution: parse_resolution(&name),
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Scan all standard artwork roots.
pub fn scan_all() -> Vec<Artwork> {
    let mut out = Vec::new();
    for d in [
        "/usr/share/backgrounds/linuxmint",
        "/usr/share/backgrounds/linuxmint-wallpapers",
        "/usr/share/backgrounds",
        "/usr/share/wallpapers",
        "/usr/share/pixmaps",
        &format!(
            "{}/.local/share/backgrounds",
            std::env::var("HOME").unwrap_or_default()
        ),
    ] {
        let dir = PathBuf::from(d);
        out.extend(scan_dir(&dir, classify_dir(&dir)));
    }
    // dedup by path
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Current wallpaper via gsettings (org.cinnamon.desktop.background picture-uri).
pub fn current_wallpaper() -> Option<String> {
    let schemas = [
        ("org.cinnamon.desktop.background", "picture-uri"),
        ("org.gnome.desktop.background", "picture-uri"),
    ];
    for (schema, key) in schemas {
        if let Ok(o) = std::process::Command::new("gsettings")
            .args(["get", schema, key])
            .output()
        {
            if o.status.success() {
                let v = String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .trim_matches('\'')
                    .to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// Resolution coverage: how many distinct WxH buckets exist.
pub fn resolution_coverage(items: &[Artwork]) -> Vec<(u32, u32, usize)> {
    let mut m: std::collections::BTreeMap<(u32, u32), usize> = Default::default();
    for a in items {
        if let Some(r) = a.resolution {
            *m.entry(r).or_insert(0) += 1;
        }
    }
    m.into_iter().map(|((w, h), n)| (w, h, n)).collect()
}

/// Findings: wallpapers without resolution info, missing common sizes.
pub fn findings(items: &[Artwork]) -> Vec<String> {
    let mut f = Vec::new();
    let no_res = items.iter().filter(|a| a.resolution.is_none()).count();
    if no_res > 0 {
        f.push(format!(
            "{no_res} images lack WxH in filename — resolution unknown"
        ));
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parse_res_name() {
        assert_eq!(
            parse_resolution("wallpaper-1920x1080.png"),
            Some((1920, 1080))
        );
        assert_eq!(parse_resolution("foo-1366x768.jpg"), Some((1366, 768)));
        assert_eq!(parse_resolution("no-res.png"), None);
        assert_eq!(parse_resolution("tiny-100x100.png"), None);
    }

    #[test]
    fn image_ext() {
        assert!(is_image("a.PNG"));
        assert!(is_image("b.webp"));
        assert!(!is_image("c.txt"));
        assert!(!is_image("d"));
    }

    #[test]
    fn scan_temp() {
        let d = std::env::temp_dir().join(format!("art-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("wp-1920x1080.png"), "x").unwrap();
        fs::write(d.join("notes.txt"), "x").unwrap();
        let v = scan_dir(&d, ArtKind::Wallpaper);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].resolution, Some((1920, 1080)));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn coverage() {
        let items = vec![
            Artwork {
                path: PathBuf::from("/a"),
                kind: ArtKind::Wallpaper,
                resolution: Some((1920, 1080)),
            },
            Artwork {
                path: PathBuf::from("/b"),
                kind: ArtKind::Wallpaper,
                resolution: Some((1920, 1080)),
            },
            Artwork {
                path: PathBuf::from("/c"),
                kind: ArtKind::Wallpaper,
                resolution: Some((1366, 768)),
            },
        ];
        let cov = resolution_coverage(&items);
        assert_eq!(cov.len(), 2);
        assert_eq!(cov.iter().find(|(w, _, _)| *w == 1920).unwrap().2, 2);
        assert_eq!(cov.iter().find(|(w, _, _)| *w == 1366).unwrap().2, 1);
    }
}
