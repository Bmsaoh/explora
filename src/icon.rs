//! Ícones desenhados com formas (sem emojis e sem depender de um tema de
//! ícones instalado): pasta azul, folha de arquivo com faixa colorida por tipo.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::fs_ops::Entry;

pub fn category_color(extension: &str) -> Color32 {
    let is = |list: &[&str]| list.iter().any(|e| extension.eq_ignore_ascii_case(e));
    if is(&["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "avif"]) {
        Color32::from_rgb(46, 160, 90) // imagem: verde
    } else if is(&["mp4", "mkv", "webm", "avi", "mov"]) {
        Color32::from_rgb(200, 70, 70) // video
    } else if is(&["mp3", "flac", "ogg", "wav", "opus", "m4a"]) {
        Color32::from_rgb(140, 90, 200)
    } else if is(&["zip", "tar", "gz", "xz", "bz2", "zst", "7z", "rar", "iso"]) {
        Color32::from_rgb(220, 140, 40) // compactado / imagem de disco
    } else if is(&[
        "rs", "py", "js", "ts", "c", "h", "cpp", "java", "go", "sh", "html", "css", "json",
        "toml", "yaml", "yml",
    ]) {
        Color32::from_rgb(60, 120, 220)
    } else if is(&["pdf"]) {
        Color32::from_rgb(190, 50, 50)
    } else if is(&["md", "txt", "log"]) {
        Color32::from_rgb(120, 130, 145)
    } else if is(&["apk", "exe", "bin", "run", "appimage"]) {
        Color32::from_rgb(30, 160, 160)
    } else {
        Color32::from_rgb(100, 110, 125)
    }
}

/// Desenha o ícone dentro de um quadrado de `size` pontos e devolve o retângulo.
pub fn draw(ui: &mut egui::Ui, entry: &Entry, size: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_in(ui.painter(), rect, entry);
    rect
}

pub fn draw_in(painter: &egui::Painter, rect: Rect, entry: &Entry) {
    if entry.is_dir {
        draw_folder(painter, rect);
    } else {
        draw_file(painter, rect, entry.extension());
    }
    if entry.is_symlink {
        // Seta de atalho no canto inferior direito.
        let corner = Pos2::new(rect.right() - rect.width() * 0.08, rect.bottom() - rect.height() * 0.08);
        let r = rect.width() * 0.16;
        painter.circle_filled(corner, r, Color32::from_rgb(240, 245, 250));
        painter.circle_stroke(corner, r, Stroke::new(1.0_f32, Color32::from_rgb(90, 100, 115)));
        let a = Pos2::new(corner.x - r * 0.45, corner.y + r * 0.45);
        let b = Pos2::new(corner.x + r * 0.45, corner.y - r * 0.45);
        painter.line_segment([a, b], Stroke::new(1.6_f32, Color32::from_rgb(50, 90, 160)));
        painter.line_segment(
            [b, Pos2::new(b.x - r * 0.55, b.y)],
            Stroke::new(1.6_f32, Color32::from_rgb(50, 90, 160)),
        );
        painter.line_segment(
            [b, Pos2::new(b.x, b.y + r * 0.55)],
            Stroke::new(1.6_f32, Color32::from_rgb(50, 90, 160)),
        );
    }
}

fn draw_folder(painter: &egui::Painter, rect: Rect) {
    let w = rect.width();
    let h = rect.height();
    let back = Color32::from_rgb(58, 118, 196);
    let front = Color32::from_rgb(96, 163, 238);
    let edge = Color32::from_rgb(44, 96, 164);

    // Aba da pasta
    let tab = Rect::from_min_max(
        Pos2::new(rect.left() + w * 0.04, rect.top() + h * 0.18),
        Pos2::new(rect.left() + w * 0.46, rect.top() + h * 0.34),
    );
    painter.rect_filled(tab, w * 0.06, back);
    // Corpo
    let body = Rect::from_min_max(
        Pos2::new(rect.left() + w * 0.04, rect.top() + h * 0.28),
        Pos2::new(rect.right() - w * 0.04, rect.bottom() - h * 0.12),
    );
    painter.rect_filled(body, w * 0.07, front);
    painter.rect_stroke(body, w * 0.07, Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    // Brilho superior
    let shine = Rect::from_min_max(
        Pos2::new(body.left() + w * 0.06, body.top() + h * 0.05),
        Pos2::new(body.right() - w * 0.06, body.top() + h * 0.13),
    );
    painter.rect_filled(shine, w * 0.04, Color32::from_rgba_unmultiplied(255, 255, 255, 70));
}

fn draw_file(painter: &egui::Painter, rect: Rect, extension: &str) {
    let w = rect.width();
    let h = rect.height();
    let page = Rect::from_min_max(
        Pos2::new(rect.left() + w * 0.20, rect.top() + h * 0.06),
        Pos2::new(rect.right() - w * 0.20, rect.bottom() - h * 0.06),
    );
    let paper = Color32::from_rgb(242, 245, 249);
    let edge = Color32::from_rgb(150, 160, 175);
    painter.rect_filled(page, w * 0.05, paper);
    painter.rect_stroke(page, w * 0.05, Stroke::new(1.0_f32, edge), StrokeKind::Inside);

    // Canto dobrado
    let fold = w * 0.18;
    let corner = vec![
        Pos2::new(page.right() - fold, page.top()),
        Pos2::new(page.right(), page.top() + fold),
        Pos2::new(page.right() - fold, page.top() + fold),
    ];
    painter.add(egui::Shape::convex_polygon(
        corner,
        Color32::from_rgb(205, 214, 226),
        Stroke::new(1.0_f32, edge),
    ));

    // Linhas de texto
    let line_color = Color32::from_rgb(175, 185, 200);
    for i in 0..3 {
        let y = page.top() + h * (0.34 + i as f32 * 0.13);
        painter.line_segment(
            [
                Pos2::new(page.left() + w * 0.10, y),
                Pos2::new(page.right() - w * 0.10, y),
            ],
            Stroke::new((h * 0.045).max(1.0), line_color),
        );
    }

    // Faixa colorida do tipo, com a extensão quando cabe
    let band = Rect::from_min_max(
        Pos2::new(page.left(), page.bottom() - h * 0.24),
        Pos2::new(page.right(), page.bottom() - h * 0.06),
    );
    painter.rect_filled(band, w * 0.03, category_color(extension));
    if w >= 44.0 && !extension.is_empty() {
        let label: String = extension.chars().take(4).collect::<String>().to_uppercase();
        painter.text(
            band.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional((h * 0.13).clamp(8.0, 13.0)),
            Color32::WHITE,
        );
    }
}
