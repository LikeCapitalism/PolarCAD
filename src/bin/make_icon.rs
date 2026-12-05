//! Renders the app icon from the same drawing as the in-app mascot.
//! `cargo run --bin make_icon` writes assets/icon/*.png.

use polarcad::ui::mascot::render_icon;
use polarcad::ui::theme::Accent;

fn main() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon");
    std::fs::create_dir_all(&out).expect("create assets/icon");
    let scarf = Accent::Blue.color(false);
    // Full-bleed square for Windows, Linux and the window icon.
    render_icon(1024, scarf, false).save_png(out.join("icon.png")).expect("write icon.png");
    // macOS shape with the standard margin and rounded tile.
    render_icon(1024, scarf, true).save_png(out.join("icon_macos.png")).expect("write icon_macos.png");
    println!("Wrote icons to {}", out.display());
}
