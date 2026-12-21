//! Explora — explorador de arquivos gráfico em Rust para Arch Linux.
//!
//! Uso: `explora [pasta-ou-arquivo]`

mod app;
mod font_data;
mod icon_data;
mod fs_ops;
mod icon;
mod thumbs;

use std::path::PathBuf;

use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle};

fn main() -> eframe::Result<()> {
    // glibc cria uma arena por thread e segura memoria livre; com as
    // threads de listagem isso infla o RSS. Uma arena + trim agressivo.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 64 * 1024);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 64 * 1024);
    }
    // Modo benchmark: explora --bench <pasta> [repetições]
    // Mede só a listagem (readdir + metadados), sem abrir janela.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|a| a.as_str()) == Some("--bench") {
        let dir = args
            .get(2)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let reps: usize = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(5);
        let mut best = f64::MAX;
        let mut count = 0;
        for _ in 0..reps {
            let t = std::time::Instant::now();
            match fs_ops::list_dir(&dir) {
                Ok(entries) => {
                    count = entries.len();
                    best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        println!("listagem de {}: {count} itens, melhor de {reps}: {best:.1} ms", dir.display());
        return Ok(());
    }

    // Quem roda pelo AppImage nunca instalou o icone no tema do sistema,
    // entao o menu mostra o generico. O app instala o proprio icone.
    std::thread::spawn(|| {
    if let Some(home) = std::env::var_os("HOME") {
        // Gerenciadores de AppImage (ex.: Shelly) criam a entrada do menu
        // com Icon=<nome do arquivo AppImage>, entao instala com esse
        // nome tambem, nao so "explora".
        let mut names = vec!["explora".to_string()];
        if let Some(appimage) = std::env::var_os("APPIMAGE") {
            if let Some(stem) = PathBuf::from(appimage).file_stem().and_then(|s| s.to_str()) {
                let stem = stem.to_lowercase();
                if !names.contains(&stem) {
                    names.push(stem);
                }
            }
        }
        let home = PathBuf::from(home);
        // Varre as entradas do menu: instala com o nome que estiver la e
        // corrige nome invalido (parenteses quebram a busca do tema).
        let (found, rewrote) = scan_desktop_entries(&home);
        for name in found {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let wrote = install_icon(&home, &names);
        if rewrote && !wrote {
            refresh_icon_caches(&home);
        }
    }
    });

    let start = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty());

    let options = eframe::NativeOptions {
        depth_buffer: 0,
        stencil_buffer: 0,
        viewport: egui::ViewportBuilder::default()
            .with_title("Explora — Arquivos")
            .with_app_id("explora")
            .with_icon(egui::IconData {
                rgba: icon_data::ICON_128_RGBA.to_vec(),
                width: 128,
                height: 128,
            })
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Explora",
        options,
        Box::new(move |cc| {
            setup_style(&cc.egui_ctx);
            Ok(Box::new(app::Explora::new(start)))
        }),
    )
}

fn setup_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(21, 25, 34);
    visuals.window_fill = Color32::from_rgb(24, 29, 39);
    visuals.extreme_bg_color = Color32::from_rgb(13, 16, 22);
    visuals.faint_bg_color = Color32::from_rgb(28, 33, 44);
    visuals.code_bg_color = Color32::from_rgb(16, 19, 25);
    visuals.selection.bg_fill = Color32::from_rgb(29, 58, 95);
    visuals.selection.stroke.color = Color32::WHITE;
    visuals.hyperlink_color = Color32::from_rgb(120, 185, 255);
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(42, 49, 63));

    let text = Color32::from_rgb(232, 238, 246);
    let border = Color32::from_rgb(42, 49, 63);
    let radius = egui::CornerRadius::same(9);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(21, 25, 34);
    visuals.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(21, 25, 34);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, text);
    visuals.widgets.noninteractive.corner_radius = radius;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(31, 37, 50);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(28, 33, 44);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, text);
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(41, 49, 66);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(36, 43, 57);
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0_f32, Color32::from_rgb(77, 163, 255));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.active.bg_fill = Color32::from_rgb(29, 58, 95);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(29, 58, 95);
    visuals.widgets.active.bg_stroke =
        egui::Stroke::new(1.0_f32, Color32::from_rgb(77, 163, 255));
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = radius;
    visuals.widgets.open.bg_fill = Color32::from_rgb(36, 43, 57);
    visuals.widgets.open.weak_bg_fill = Color32::from_rgb(36, 43, 57);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, text);
    visuals.widgets.open.corner_radius = radius;
    ctx.set_visuals(visuals);

    // So a fonte que a interface usa (antes vinham 4 embutidas).
    let mut fonts = egui::FontDefinitions::empty();
    fonts.font_data.insert(
        "Ubuntu-Light".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(font_data::UBUNTU_LIGHT)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .insert(family, vec!["Ubuntu-Light".to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| o.preload_font_glyphs = false);
    // O atlas de fontes nasce com a largura maxima da GPU (ate 16384px,
    // pixels f32: dezenas de MiB). Um passe vazio com teto de 2048 cria
    // o atlas pequeno antes do eframe informar o maximo real.
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            native_pixels_per_point: Some(ctx.pixels_per_point()),
            ..Default::default()
        },
    );
    let _ = ctx.run(
        egui::RawInput {
            viewports,
            max_texture_side: Some(1024),
            ..Default::default()
        },
        |_| {},
    );

    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(14.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(21.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        );
    });
}

/// Grava o icone do Explora no tema hicolor do usuario, se faltar ou
/// estiver desatualizado. Silencioso em caso de erro: icone nao pode
/// impedir o app de abrir.
fn install_icon(home: &std::path::Path, names: &[String]) -> bool {
    // pixmaps: fallback que alguns lancadores ainda consultam
    let pixmaps = home.join(".local/share/pixmaps/explora.png");
    let png256: &[u8] = icon_data::ICON_256_PNG;
    if std::fs::read(&pixmaps).map(|cur| cur != png256).unwrap_or(true) {
        if let Some(parent) = pixmaps.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&pixmaps, png256);
    }
    let variants: [(&str, &str, &[u8]); 3] = [
        ("256x256", "png", icon_data::ICON_256_PNG),
        ("512x512", "png", icon_data::ICON_512_PNG),
        ("scalable", "svg", include_bytes!("../assets/explora.svg")),
    ];
    let mut wrote = false;
    for name in names {
        for (size, ext, bytes) in variants {
            let dest = home.join(format!(".local/share/icons/hicolor/{size}/apps/{name}.{ext}"));
            if std::fs::read(&dest).map(|cur| cur == bytes).unwrap_or(false) {
                continue;
            }
            if let Some(parent) = dest.parent() {
                if std::fs::create_dir_all(parent).is_err() {
                    continue;
                }
            }
            if std::fs::write(&dest, bytes).is_ok() {
                wrote = true;
            }
        }
    }
    if wrote {
        refresh_icon_caches(home);
    }
    wrote
}

fn refresh_icon_caches(home: &std::path::Path) {
    let hicolor = home.join(".local/share/icons/hicolor");
    let _ = std::process::Command::new("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(&hicolor)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    for tool in ["kbuildsycoca6", "kbuildsycoca5"] {
        let _ = std::process::Command::new(tool)
            .arg("--noincremental")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Procura entradas .desktop do Explora no menu do usuario. Devolve os
/// nomes de icone encontrados e se corrigiu algum nome invalido
/// (fora de [A-Za-z0-9._-], ex.: "explora-x86_64-(1)") para "explora".
fn scan_desktop_entries(home: &std::path::Path) -> (Vec<String>, bool) {
    let dir = home.join(".local/share/applications");
    let mut names = Vec::new();
    let mut rewrote = false;
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return (names, rewrote);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let is_explora = text.lines().any(|l| {
            l.eq_ignore_ascii_case("Name=Explora")
                || (l.starts_with("Exec=") && l.to_lowercase().contains("explora"))
        });
        if !is_explora {
            continue;
        }
        for line in text.lines() {
            if let Some(icon) = line.strip_prefix("Icon=") {
                let icon = icon.trim();
                if icon.is_empty() || icon.contains('/') {
                    continue;
                }
                // Caminho absoluto dispensa tema e cache: o menu le o
                // arquivo direto. Nome de tema ja falhou aqui mais de
                // uma vez (cache, parenteses, tema sem fallback).
                let abs = home
                    .join(".local/share/icons/hicolor/256x256/apps/explora.png")
                    .display()
                    .to_string();
                if icon != abs {
                    let fixed = text.replace(line, &format!("Icon={abs}"));
                    if std::fs::write(&path, fixed).is_ok() {
                        rewrote = true;
                    }
                }
                names.push("explora".to_string());
            }
        }
    }
    (names, rewrote)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instala_icone_no_tema_do_usuario() {
        let home = std::env::temp_dir().join(format!("explora-icon-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let names = vec!["explora".to_string(), "explora-x86_64-(1)".to_string()];
        assert!(install_icon(&home, &names), "primeira vez grava");
        for rel in [
            ".local/share/icons/hicolor/256x256/apps/explora.png",
            ".local/share/icons/hicolor/512x512/apps/explora.png",
            ".local/share/icons/hicolor/scalable/apps/explora.svg",
        ] {
            let data = std::fs::read(home.join(rel)).expect(rel);
            assert!(data.len() > 100, "{rel} pequeno demais");
        }
        let png = std::fs::read(home.join(".local/share/icons/hicolor/256x256/apps/explora.png")).unwrap();
        assert_eq!(&png[..4], b"\x89PNG", "PNG valido");
        assert!(
            home.join(".local/share/icons/hicolor/256x256/apps/explora-x86_64-(1).png").exists(),
            "nome do AppImage tambem instalado"
        );
        assert!(!install_icon(&home, &names), "segunda vez nao regrava");
        // entrada do menu com nome invalido e corrigida
        let apps = home.join(".local/share/applications");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(
            apps.join("explora.desktop"),
            "[Desktop Entry]\nName=Explora\nExec=/tmp/Explora-x86_64-(1).AppImage\nIcon=explora-x86_64-(1)\n",
        )
        .unwrap();
        let (found, rewrote) = scan_desktop_entries(&home);
        assert!(rewrote, "nome invalido corrigido");
        assert!(found.contains(&"explora".to_string()));
        let fixed = std::fs::read_to_string(apps.join("explora.desktop")).unwrap();
        assert!(fixed.contains("Icon=/"), "entrada com caminho absoluto: {fixed}");
        assert!(fixed.contains("explora.png"), "aponta pro png: {fixed}");
        let _ = std::fs::remove_dir_all(&home);
    }
}
