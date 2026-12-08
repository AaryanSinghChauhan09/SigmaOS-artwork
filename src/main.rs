#![forbid(unsafe_code)]
use sigmaos_artwork::*;

fn main() {
    let items = scan_all();
    let wp = items
        .iter()
        .filter(|a| a.kind == ArtKind::Wallpaper)
        .count();
    println!("artwork: {} total, {} wallpapers", items.len(), wp);
    if let Some(w) = current_wallpaper() {
        println!("current wallpaper: {w}");
    }
    let cov = resolution_coverage(&items);
    println!("resolutions covered: {}", cov.len());
    for (w, h, n) in cov.iter().take(10) {
        println!("  {w}x{h}: {n}");
    }
    for f in findings(&items) {
        println!("finding: {f}");
    }
    for a in items.iter().take(8) {
        println!("  {:?} {}", a.kind, a.path.display());
    }
}
