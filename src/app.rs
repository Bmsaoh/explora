//! Interface do Explora: barra de ferramentas, locais, lista/grade,
//! painel de detalhes e diálogos.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Key, Pos2, Rect, RichText, Sense, Vec2,
};

use crate::fs_ops::{self, Entry};
use crate::icon;
use crate::thumbs::{self, Thumbs};

// Paleta da interface (escura/clara, alternável e persistente)
pub static LIGHT_THEME: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn pick(dark: (u8, u8, u8), light: (u8, u8, u8)) -> Color32 {
    let c = if LIGHT_THEME.load(std::sync::atomic::Ordering::Relaxed) {
        light
    } else {
        dark
    };
    Color32::from_rgb(c.0, c.1, c.2)
}
fn c_bg() -> Color32 { pick((18, 22, 31), (238, 241, 246)) }
fn c_panel() -> Color32 { pick((23, 29, 41), (246, 248, 251)) }
fn c_surface() -> Color32 { pick((28, 36, 51), (255, 255, 255)) }
fn c_card() -> Color32 { pick((25, 32, 46), (255, 255, 255)) }
fn c_hover() -> Color32 { pick((34, 43, 60), (226, 232, 242)) }
fn c_border() -> Color32 { pick((38, 48, 67), (203, 211, 224)) }
fn c_text() -> Color32 { pick((232, 238, 246), (28, 36, 48)) }
fn c_muted() -> Color32 { pick((148, 160, 178), (92, 104, 122)) }
fn c_faint() -> Color32 { pick((110, 121, 140), (122, 134, 152)) }
fn c_accent() -> Color32 { pick((77, 163, 255), (25, 105, 210)) }
fn c_selected_bg() -> Color32 { pick((29, 58, 95), (205, 226, 250)) }
fn c_primary() -> Color32 { pick((35, 105, 195), (25, 105, 210)) }

pub fn apply_theme(ctx: &egui::Context, light: bool) {
    LIGHT_THEME.store(light, std::sync::atomic::Ordering::Relaxed);
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = c_panel();
    visuals.window_fill = c_card();
    visuals.extreme_bg_color = c_bg();
    visuals.faint_bg_color = c_surface();
    visuals.code_bg_color = c_bg();
    visuals.selection.bg_fill = c_selected_bg();
    visuals.selection.stroke.color = c_text();
    visuals.hyperlink_color = c_accent();
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.menu_corner_radius = egui::CornerRadius::same(10);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, c_border());
    let radius = egui::CornerRadius::same(9);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
        widget.fg_stroke = egui::Stroke::new(1.0_f32, c_text());
        widget.bg_stroke = egui::Stroke::new(1.0_f32, c_border());
    }
    visuals.widgets.noninteractive.bg_fill = c_panel();
    visuals.widgets.noninteractive.weak_bg_fill = c_panel();
    visuals.widgets.inactive.bg_fill = c_surface();
    visuals.widgets.inactive.weak_bg_fill = c_surface();
    visuals.widgets.hovered.bg_fill = c_hover();
    visuals.widgets.hovered.weak_bg_fill = c_hover();
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, c_accent());
    visuals.widgets.active.bg_fill = c_selected_bg();
    visuals.widgets.active.weak_bg_fill = c_selected_bg();
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, c_accent());
    visuals.widgets.open.bg_fill = c_hover();
    visuals.widgets.open.weak_bg_fill = c_hover();
    ctx.set_visuals(visuals);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewMode {
    List,
    Grid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortBy {
    Name,
    Size,
    Modified,
    Type,
}

impl SortBy {
    fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Nome",
            SortBy::Size => "Tamanho",
            SortBy::Modified => "Modificado",
            SortBy::Type => "Tipo",
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            SortBy::Name => "nome",
            SortBy::Size => "tamanho",
            SortBy::Modified => "modificado",
            SortBy::Type => "tipo",
        }
    }
    fn from_str(s: &str) -> SortBy {
        match s {
            "tamanho" => SortBy::Size,
            "modificado" => SortBy::Modified,
            "tipo" => SortBy::Type,
            _ => SortBy::Name,
        }
    }
}

#[derive(Clone, PartialEq)]
enum Dialog {
    None,
    NewFolder,
    NewFile,
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    OpenWith(PathBuf),
}

enum Action {
    Navigate(PathBuf),
    Open(Rc<Entry>),
    Back,
    Forward,
    Up,
    Refresh,
    NewFolder,
    NewFile,
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
    Paste,
    Duplicate(Vec<PathBuf>),
    CopyPath(Vec<PathBuf>),
    OpenTerminal,
    AddFavorite(PathBuf),
    RemoveFavorite(PathBuf),
    UndoTrash,
    OpenWith(PathBuf, String),
    OpenWithCustom(PathBuf),
    OpenTerminalIn(PathBuf),
    PasteInto(PathBuf),
    Compress(Vec<PathBuf>, bool),
    Extract(PathBuf),
}

type LoadResult = (u64, PathBuf, Result<Vec<Entry>, String>);

struct JobOutcome {
    result: Result<(), String>,
    destinations: Vec<PathBuf>,
    moves: Vec<(PathBuf, PathBuf)>,
    verb: &'static str,
}

/// Cópia/movimentação em segundo plano, com progresso e cancelamento.
struct Job {
    label: String,
    total: Arc<Mutex<u64>>,
    done: Arc<Mutex<u64>>,
    cancelled: Arc<AtomicBool>,
    rx: Receiver<JobOutcome>,
}

enum Undo {
    Trash(Vec<(PathBuf, PathBuf)>),
    /// (origem, destino) de mover/renomear.
    Move(Vec<(PathBuf, PathBuf)>),
}

/// Estado guardado de uma aba inativa.
#[derive(Clone)]
struct TabState {
    current: PathBuf,
    entries: Vec<Rc<Entry>>,
    selected: HashSet<PathBuf>,
    anchor: Option<PathBuf>,
    history: Vec<PathBuf>,
    history_index: usize,
    search: String,
}

pub struct Explora {
    current: PathBuf,
    entries: Vec<Rc<Entry>>,
    selected: HashSet<PathBuf>,
    anchor: Option<PathBuf>,
    drag_paths: Vec<PathBuf>,
    drag_start: Option<Pos2>,
    dragging: bool,
    band_start: Option<Pos2>,
    band_base: HashSet<PathBuf>,
    drop_targets: Vec<(Rect, PathBuf)>,
    item_rects: Vec<(Rect, PathBuf)>,
    history: Vec<PathBuf>,
    history_index: usize,
    search: String,
    show_hidden: bool,
    sort_by: SortBy,
    ascending: bool,
    view: ViewMode,
    status: String,
    error: Option<String>,
    path_input: String,
    editing_path: bool,
    path_focus_pending: bool,
    dialog: Dialog,
    dialog_input: String,
    dialog_focus_pending: bool,
    clipboard: Option<(Vec<PathBuf>, bool)>, // (caminhos, é recortar)
    favorites: Vec<PathBuf>,
    mounts: Vec<PathBuf>,
    undo_stack: Vec<Undo>,
    preview_cache: Option<(PathBuf, String)>,
    count_cache: Option<(PathBuf, usize)>,
    entries_version: u64,
    visible_cache: Option<((u64, String, bool, SortBy, bool), Rc<Vec<Rc<Entry>>>)>,
    saved_settings: (ViewMode, bool, SortBy, bool, bool, bool),
    sidebar_collapsed: bool,
    light_theme: bool,
    recursive_search: bool,
    search_results: Option<Vec<Rc<Entry>>>,
    search_key: (String, PathBuf, bool),
    search_rx: Option<Receiver<(u64, Vec<Entry>)>>,
    search_generation: u64,
    recents: Vec<PathBuf>,
    archive_rx: Option<Receiver<Result<String, String>>>,
    dual_pane: bool,
    pane2_current: PathBuf,
    pane2_entries: Vec<Rc<Entry>>,
    pane2_selected: Option<PathBuf>,
    open_with_search: String,
    open_with_cmd: String,
    all_apps_cache: Option<Vec<fs_ops::DesktopApp>>,
    app_icons: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    theme_applied: bool,
    // Carregamento assíncrono da pasta (interface nunca trava esperando o disco)
    loading: bool,
    load_generation: u64,
    load_rx: Option<Receiver<LoadResult>>,
    // Caches do que antes era recalculado a cada quadro
    places_cache: Vec<(String, PathBuf)>,
    free_cache: Option<u64>,
    meta_cache: Option<(PathBuf, Option<u32>)>,
    // Trabalho em segundo plano (copiar/mover/duplicar)
    job: Option<Job>,
    // Vigilância da pasta atual via inotify (atualiza sozinho, sem polling)
    watch_target: Arc<Mutex<PathBuf>>,
    watch_rx: Receiver<()>,
    last_auto_reload: Instant,
    egui_ctx: Arc<Mutex<Option<egui::Context>>>,
    // Rolagem controlada (para navegação por teclado acompanhar a seleção)
    list_offset: f32,
    grid_offset: f32,
    list_viewport_h: f32,
    grid_viewport_h: f32,
    grid_columns: usize,
    config_dir: PathBuf,
    opener_cmd: Option<String>,
    terminal_cmd: Option<String>,
    open_rx: Option<Receiver<String>>,
    trash_root: Option<PathBuf>,
    last_click: Option<(PathBuf, f64)>,
    apps_cache: Option<(String, Vec<fs_ops::DesktopApp>)>,
    thumbs: Thumbs,
    tabs: Vec<TabState>,
    active_tab: usize,
    applications_dirs: Option<Vec<PathBuf>>,
}

impl Explora {
    pub fn new(start: Option<PathBuf>) -> Self {
        Self::with_config_dir(start, config_dir())
    }

    fn with_config_dir(start: Option<PathBuf>, cfg_dir: PathBuf) -> Self {
        let home = fs_ops::home_dir();
        let (current, selected) = match start {
            Some(p) if p.is_dir() => (p, HashSet::new()),
            Some(p) if p.exists() => (
                p.parent().map(|d| d.to_path_buf()).unwrap_or(home),
                HashSet::from([p]),
            ),
            _ => (home, HashSet::new()),
        };
        let (view, show_hidden, sort_by, ascending, light_theme, sidebar_collapsed) =
            load_settings(&cfg_dir);
        let watch_target = Arc::new(Mutex::new(current.clone()));
        let egui_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
        let watch_rx = spawn_watcher(Arc::clone(&watch_target), Arc::clone(&egui_ctx));
        let places_cache = compute_places();
        let free_cache = fs_ops::free_space(&current);
        let mut app = Explora {
            current: current.clone(),
            entries: Vec::new(),
            anchor: selected.iter().next().cloned(),
            selected,
            drag_paths: Vec::new(),
            drag_start: None,
            dragging: false,
            band_start: None,
            band_base: HashSet::new(),
            drop_targets: Vec::new(),
            item_rects: Vec::new(),
            history: vec![current],
            history_index: 0,
            search: String::new(),
            show_hidden,
            sort_by,
            ascending,
            view,
            status: String::new(),
            error: None,
            path_input: String::new(),
            editing_path: false,
            path_focus_pending: false,
            dialog: Dialog::None,
            dialog_input: String::new(),
            dialog_focus_pending: false,
            clipboard: None,
            favorites: load_favorites(&cfg_dir),
            mounts: fs_ops::removable_mounts(),
            undo_stack: Vec::new(),
            preview_cache: None,
            count_cache: None,
            entries_version: 0,
            visible_cache: None,
            saved_settings: (view, show_hidden, sort_by, ascending, light_theme, sidebar_collapsed),
            sidebar_collapsed,
            light_theme,
            theme_applied: false,
            recursive_search: false,
            search_results: None,
            search_key: (String::new(), PathBuf::new(), false),
            search_rx: None,
            search_generation: 0,
            recents: load_recents(),
            archive_rx: None,
            dual_pane: false,
            pane2_current: fs_ops::home_dir(),
            pane2_entries: Vec::new(),
            pane2_selected: None,
            open_with_search: String::new(),
            open_with_cmd: String::new(),
            all_apps_cache: None,
            app_icons: std::collections::HashMap::new(),
            loading: false,
            load_generation: 0,
            load_rx: None,
            places_cache,
            free_cache,
            meta_cache: None,
            job: None,
            watch_target,
            watch_rx,
            last_auto_reload: Instant::now(),
            egui_ctx: Arc::clone(&egui_ctx),
            list_offset: 0.0,
            grid_offset: 0.0,
            list_viewport_h: 600.0,
            grid_viewport_h: 600.0,
            grid_columns: 1,
            config_dir: cfg_dir,
            opener_cmd: std::env::var("EXPLORA_ABRIDOR").ok().filter(|v| !v.is_empty()),
            terminal_cmd: None,
            open_rx: None,
            trash_root: None,
            last_click: None,
            apps_cache: None,
            thumbs: Thumbs::new(Arc::clone(&egui_ctx)),
            tabs: Vec::new(),
            active_tab: 0,
            applications_dirs: None,
        };
        app.reload();
        app
    }

    /// Pede a listagem da pasta atual numa thread separada. A janela abre e
    /// navega na hora; o resultado entra quando ficar pronto (e resultados
    /// de pastas anteriores são descartados pela geração).
    fn reload(&mut self) {
        self.load_generation += 1;
        let generation = self.load_generation;
        self.loading = true;
        if let Ok(mut target) = self.watch_target.lock() {
            *target = self.current.clone();
        }
        let (tx, rx): (Sender<LoadResult>, Receiver<LoadResult>) =
            std::sync::mpsc::channel();
        self.load_rx = Some(rx);
        let dir = self.current.clone();
        let ctx_holder = Arc::clone(&self.egui_ctx);
        std::thread::spawn(move || {
            let result = fs_ops::list_dir(&dir);
            let _ = tx.send((generation, dir, result));
            if let Ok(holder) = ctx_holder.lock() {
                if let Some(ctx) = holder.as_ref() {
                    ctx.request_repaint();
                }
            }
        });
    }

    fn poll_load(&mut self) {
        let Some(rx) = &self.load_rx else { return };
        let Ok((generation, dir, result)) = rx.try_recv() else {
            return;
        };
        if generation != self.load_generation || dir != self.current {
            return; // resultado velho, de outra pasta
        }
        self.loading = false;
        self.load_rx = None;
        match result {
            Ok(entries) => {
                // Rc: a lista visivel compartilha as entradas em vez de
                // clonar a pasta inteira (strings e tudo).
                self.entries = entries.into_iter().map(Rc::new).collect();
                self.entries.shrink_to_fit();
                // Devolve ao sistema a memoria temporaria da listagem.
                unsafe { libc::malloc_trim(0) };
                let present: HashSet<&PathBuf> =
                    self.entries.iter().map(|e| &e.path).collect();
                self.selected.retain(|p| present.contains(p));
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(e);
            }
        }
        self.mounts = fs_ops::removable_mounts();
        self.places_cache = compute_places();
        self.free_cache = fs_ops::free_space(&self.current);
        self.count_cache = None;
        self.meta_cache = None;
        self.entries_version += 1;
    }

    fn poll_watch(&mut self) {
        let mut changed = false;
        while self.watch_rx.try_recv().is_ok() {
            changed = true;
        }
        if changed
            && !self.loading
            && self.job.is_none()
            && self.last_auto_reload.elapsed().as_millis() > 400
        {
            self.last_auto_reload = Instant::now();
            self.reload();
        }
    }

    fn start_copy_jobs(
        &mut self,
        items: Vec<(PathBuf, PathBuf, bool)>, // (origem, destino, remover origem)
        verb: &'static str,
    ) {
        if items.is_empty() {
            return;
        }
        let total = Arc::new(Mutex::new(0u64));
        let done = Arc::new(Mutex::new(0u64));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let label = if items.len() == 1 {
            format!(
                "{} {}",
                verb,
                items[0]
                    .0
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        } else {
            format!("{} {} itens", verb, items.len())
        };
        let total_thread = Arc::clone(&total);
        let done_thread = Arc::clone(&done);
        let cancelled_thread = Arc::clone(&cancelled);
        let ctx_holder = Arc::clone(&self.egui_ctx);
        std::thread::spawn(move || {
            if let Ok(mut t) = total_thread.lock() {
                *t = items.iter().map(|(src, _, _)| fs_ops::total_size(src)).sum();
            }
            let mut copied: u64 = 0;
            let mut destinations = Vec::new();
            let mut moves = Vec::new();
            let mut result: Result<(), String> = Ok(());
            for (src, destination, remove_src) in &items {
                if cancelled_thread.load(AtomicOrdering::Relaxed) {
                    result = Err("cancelado".to_owned());
                    break;
                }
                let mut progress = |bytes: u64| {
                    copied += bytes;
                    if let Ok(mut d) = done_thread.lock() {
                        *d = copied;
                    }
                };
                result = fs_ops::copy_recursive_progress(
                    src,
                    destination,
                    &cancelled_thread,
                    &mut progress,
                )
                .and_then(|()| {
                    if *remove_src {
                        fs_ops::remove_recursive(src)
                    } else {
                        Ok(())
                    }
                });
                if result.is_err() {
                    break;
                }
                destinations.push(destination.clone());
                if *remove_src {
                    moves.push((src.clone(), destination.clone()));
                }
            }
            let _ = tx.send(JobOutcome {
                result,
                destinations,
                moves,
                verb,
            });
            if let Ok(holder) = ctx_holder.lock() {
                if let Some(ctx) = holder.as_ref() {
                    ctx.request_repaint();
                }
            }
        });
        self.job = Some(Job {
            label,
            total,
            done,
            cancelled,
            rx,
        });
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        let Ok(outcome) = job.rx.try_recv() else { return };
        self.job = None;
        match outcome.result {
            Ok(()) => {
                self.status = if outcome.destinations.len() == 1 {
                    format!("{}: {}", outcome.verb, outcome.destinations[0].display())
                } else {
                    format!("{}: {} itens", outcome.verb, outcome.destinations.len())
                };
                self.reload();
                if !outcome.moves.is_empty() {
                    self.undo_stack.push(Undo::Move(outcome.moves));
                }
                self.anchor = outcome.destinations.first().cloned();
                self.selected = outcome.destinations.into_iter().collect();
            }
            Err(e) if e == "cancelado" => {
                self.status = "Operação cancelada.".to_owned();
                self.reload();
            }
            Err(e) => {
                self.error = Some(format!("Falha na operação: {e}"));
                self.reload();
            }
        }
    }


    fn snapshot_tab(&self) -> TabState {
        TabState {
            current: self.current.clone(),
            entries: self.entries.clone(),
            selected: self.selected.clone(),
            anchor: self.anchor.clone(),
            history: self.history.clone(),
            history_index: self.history_index,
            search: self.search.clone(),
        }
    }

    fn restore_tab(&mut self, tab: TabState) {
        self.current = tab.current;
        self.entries = tab.entries;
        self.selected = tab.selected;
        self.anchor = tab.anchor;
        self.history = tab.history;
        self.history_index = tab.history_index;
        self.search = tab.search;
        self.entries_version += 1;
        self.visible_cache = None;
        self.free_cache = None;
        self.reload();
    }

    /// Garante que a lista de abas reflita a aba ativa atual.
    fn sync_tabs(&mut self) {
        if self.tabs.is_empty() {
            self.tabs.push(self.snapshot_tab());
            self.active_tab = 0;
        } else if self.active_tab < self.tabs.len() {
            self.tabs[self.active_tab] = self.snapshot_tab();
        }
    }

    fn new_tab(&mut self, path: PathBuf) {
        self.sync_tabs();
        let tab = TabState {
            current: path.clone(),
            entries: Vec::new(),
            selected: HashSet::new(),
            anchor: None,
            history: vec![path],
            history_index: 0,
            search: String::new(),
        };
        self.tabs.push(tab.clone());
        self.active_tab = self.tabs.len() - 1;
        self.restore_tab(tab);
    }

    fn switch_tab(&mut self, index: usize) {
        self.sync_tabs();
        if index >= self.tabs.len() || index == self.active_tab {
            return;
        }
        self.active_tab = index;
        let tab = self.tabs[index].clone();
        self.restore_tab(tab);
    }

    fn close_tab(&mut self, index: usize) {
        self.sync_tabs();
        if self.tabs.len() <= 1 || index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if index < self.active_tab {
            self.active_tab -= 1;
            return; // aba ativa nao mudou de conteudo
        } else if index != self.active_tab {
            return;
        }
        let tab = self.tabs[self.active_tab].clone();
        self.restore_tab(tab);
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        self.sync_tabs();
        let mut switch: Option<usize> = None;
        let mut close: Option<usize> = None;
        let mut new = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, tab) in self.tabs.iter().enumerate() {
                let name = tab
                    .current
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "/".to_owned());
                let active = i == self.active_tab;
                let fill = if active { c_accent() } else { Color32::from_rgb(35, 42, 56) };
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(150.0, 28.0),
                    Sense::click(),
                );
                self.drop_targets.push((rect, tab.current.clone()));
                let painter = ui.painter();
                painter.rect_filled(rect, 8.0, fill);
                painter.text(
                    Pos2::new(rect.left() + 10.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    truncate(&name, 16),
                    egui::FontId::proportional(13.0),
                    if active { Color32::WHITE } else { c_text() },
                );
                let close_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 14.0, rect.center().y),
                    Vec2::splat(16.0),
                );
                painter.text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    egui::FontId::proportional(14.0),
                    if active { Color32::WHITE } else { c_muted() },
                );
                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        if close_rect.contains(pos) {
                            close = Some(i);
                        } else {
                            switch = Some(i);
                        }
                    }
                }
                if response.middle_clicked() {
                    close = Some(i);
                }
            }
            if ui.button("+").on_hover_text("Nova aba (Ctrl+T)").clicked() {
                new = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Painel duplo").on_hover_text("F3").clicked() {
                    self.toggle_dual_pane();
                }
                ui.checkbox(&mut self.recursive_search, "Busca em subpastas");
                let label = if self.light_theme { "Tema escuro" } else { "Tema claro" };
                if ui.button(label).clicked() {
                    self.light_theme = !self.light_theme;
                    apply_theme(ui.ctx(), self.light_theme);
                }
            });
        });
        if let Some(i) = close {
            self.close_tab(i);
        } else if let Some(i) = switch {
            self.switch_tab(i);
        } else if new {
            let path = self.current.clone();
            self.new_tab(path);
        }
    }

    fn navigate(&mut self, path: PathBuf) {
        let path = fs::canonicalize(&path).unwrap_or(path);
        if !path.is_dir() {
            self.error = Some(format!("{} não é uma pasta acessível.", path.display()));
            return;
        }
        if path == self.current {
            self.reload();
            return;
        }
        self.history.truncate(self.history_index + 1);
        self.history.push(path.clone());
        self.history_index = self.history.len() - 1;
        self.current = path;
        self.clear_selection();
        self.search.clear();
        self.editing_path = false;
        self.list_offset = 0.0;
        self.grid_offset = 0.0;
        self.entries.clear();
        self.entries_version += 1;
        self.reload();
    }

    fn go_history(&mut self, delta: isize) {
        let next = self.history_index as isize + delta;
        if next < 0 || next as usize >= self.history.len() {
            return;
        }
        self.history_index = next as usize;
        self.current = self.history[self.history_index].clone();
        self.clear_selection();
        self.search.clear();
        self.editing_path = false;
        self.list_offset = 0.0;
        self.grid_offset = 0.0;
        self.entries.clear();
        self.entries_version += 1;
        self.reload();
    }

    /// Lista filtrada/ordenada com cache: só recalcula quando a pasta,
    /// a busca, os ocultos ou a ordenação mudam (não a cada quadro).


    fn compress(&mut self, paths: Vec<PathBuf>, tar_gz: bool) {
        if paths.is_empty() {
            return;
        }
        let base = if paths.len() == 1 {
            paths[0]
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "arquivo".to_owned())
        } else {
            "arquivos".to_owned()
        };
        let ext = if tar_gz { "tar.gz" } else { "zip" };
        let dest = fs_ops::unique_destination(&self.current, &format!("{base}.{ext}"));
        let (tx, rx) = std::sync::mpsc::channel();
        self.archive_rx = Some(rx);
        self.status = format!("Compactando para {}...", dest.display());
        let ctx_holder = Arc::clone(&self.egui_ctx);
        std::thread::spawn(move || {
            let result = if tar_gz {
                crate::archive::compress_tar_gz(&paths, &dest)
            } else {
                crate::archive::compress_zip(&paths, &dest)
            };
            let _ = tx.send(result.map(|_| format!("Compactado: {}", dest.display())));
            if let Ok(holder) = ctx_holder.lock() {
                if let Some(ctx) = holder.as_ref() {
                    ctx.request_repaint();
                }
            }
        });
    }

    fn extract_archive(&mut self, path: PathBuf) {
        let dest = self.current.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.archive_rx = Some(rx);
        self.status = format!("Descompactando {}...", path.display());
        let ctx_holder = Arc::clone(&self.egui_ctx);
        std::thread::spawn(move || {
            let result = crate::archive::extract(&path, &dest)
                .map(|n| format!("Descompactados {n} arquivo(s) de {}", path.display()));
            let _ = tx.send(result);
            if let Ok(holder) = ctx_holder.lock() {
                if let Some(ctx) = holder.as_ref() {
                    ctx.request_repaint();
                }
            }
        });
    }


    fn set_default_app(&mut self, entry: &Entry, app: &fs_ops::DesktopApp) {
        let Some(mime) = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(fs_ops::mime_for_extension)
        else {
            self.error = Some("Tipo de arquivo desconhecido.".to_owned());
            return;
        };
        if app.id.is_empty() {
            self.error = Some("Programa sem arquivo .desktop.".to_owned());
            return;
        }
        match clean_command("xdg-mime")
            .args(["default", &app.id, mime])
            .status()
        {
            Ok(status) if status.success() => {
                self.status = format!("{} agora abre {} por padrão.", app.name, mime);
            }
            Ok(status) => {
                self.error = Some(format!("xdg-mime saiu com {status}"));
            }
            Err(e) => {
                self.error = Some(format!("Não foi possível definir padrão: {e}"));
            }
        }
    }


    fn toggle_dual_pane(&mut self) {
        self.dual_pane = !self.dual_pane;
        if self.dual_pane {
            if self.pane2_current == self.current {
                self.pane2_current = self
                    .current
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(fs_ops::home_dir);
            }
            self.reload_pane2();
        }
    }

    fn reload_pane2(&mut self) {
        self.pane2_entries = fs_ops::list_dir(&self.pane2_current)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| self.show_hidden || !e.name().starts_with('.'))
            .map(Rc::new)
            .collect();
        self.pane2_entries
            .sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| {
                fs_ops::natural_cmp(&a.name_lower, &b.name_lower)
            }));
    }

    fn pane2_ui(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        ui.horizontal(|ui| {
            if ui.button("↑").on_hover_text("Pasta acima").clicked() {
                if let Some(parent) = self.pane2_current.parent() {
                    self.pane2_current = parent.to_path_buf();
                    self.reload_pane2();
                }
            }
            ui.label(
                RichText::new(self.pane2_current.display().to_string())
                    .small()
                    .strong(),
            );
        });
        ui.separator();
        let area = ui.max_rect();
        self.drop_targets.push((area, self.pane2_current.clone()));
        let entries = self.pane2_entries.clone();
        egui::ScrollArea::vertical()
            .id_salt("painel2")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for entry in &entries {
                    let selected = self.pane2_selected.as_ref() == Some(&entry.path);
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 32.0),
                        Sense::click_and_drag(),
                    );
                    if entry.is_dir {
                        self.drop_targets.push((rect, entry.path.clone()));
                    }
                    let painter = ui.painter();
                    if selected {
                        painter.rect_filled(rect, 8.0, c_selected_bg());
                        let bar = Rect::from_min_max(
                            Pos2::new(rect.left(), rect.top() + 6.0),
                            Pos2::new(rect.left() + 3.0, rect.bottom() - 6.0),
                        );
                        painter.rect_filled(bar, 2.0, c_accent());
                    } else if response.hovered() {
                        painter.rect_filled(rect, 8.0, c_hover());
                    }
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(rect.left() + 6.0, rect.center().y - 11.0),
                        Vec2::splat(22.0),
                    );
                    icon::draw_in(painter, icon_rect, entry);
                    painter.text(
                        Pos2::new(rect.left() + 36.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        truncate(&entry.name(), 34),
                        FontId::proportional(13.5),
                        c_text(),
                    );
                    if response.clicked() {
                        self.pane2_selected = Some(entry.path.clone());
                    }
                    if response.double_clicked() {
                        if entry.is_dir {
                            self.pane2_current = entry.path.clone();
                            self.pane2_selected = None;
                            self.reload_pane2();
                        } else {
                            *action = Some(Action::Open(entry.clone()));
                        }
                    }
                    if response.drag_started() {
                        self.pane2_selected = Some(entry.path.clone());
                        self.drag_paths = vec![entry.path.clone()];
                        self.drag_start = ui.input(|i| i.pointer.interact_pos());
                        self.dragging = false;
                    }
                    if response.dragged() {
                        if let (Some(start), Some(pos)) =
                            (self.drag_start, ui.input(|i| i.pointer.interact_pos()))
                        {
                            if start.distance(pos) > 6.0 {
                                self.dragging = true;
                            }
                        }
                    }
                    if response.drag_stopped() {
                        if self.dragging {
                            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                                let ctrl = ui.input(|i| i.modifiers.ctrl);
                                let target = self
                                    .drop_targets
                                    .iter()
                                    .rev()
                                    .find(|(r, path)| {
                                        r.contains(pos)
                                            && *path != self.pane2_current
                                            && !self.drag_paths.contains(path)
                                    })
                                    .map(|(_, path)| path.clone());
                                if let Some(target) = target {
                                    let paths = self.drag_paths.clone();
                                    self.transfer(&paths, &target, !ctrl);
                                    self.reload_pane2();
                                }
                            }
                        }
                        self.dragging = false;
                        self.drag_paths.clear();
                        self.drag_start = None;
                    }
                }
            });
    }

    fn poll_archive(&mut self) {
        if let Some(rx) = &self.archive_rx {
            if let Ok(result) = rx.try_recv() {
                match result {
                    Ok(message) => self.status = message,
                    Err(message) => self.error = Some(message),
                }
                self.archive_rx = None;
                self.reload();
            }
        }
    }

    fn poll_search(&mut self) {
        if let Some(rx) = &self.search_rx {
            if let Ok((generation, results)) = rx.try_recv() {
                if generation == self.search_generation {
                    self.status = format!("{} resultado(s) nas subpastas", results.len());
                    self.search_results = Some(results.into_iter().map(Rc::new).collect());
                    self.entries_version += 1;
                    self.visible_cache = None;
                }
                self.search_rx = None;
            }
        }
        let key = (
            self.search.trim().to_lowercase(),
            self.current.clone(),
            self.recursive_search,
        );
        if key != self.search_key {
            self.search_key = key.clone();
            self.search_results = None;
            if key.2 && !key.0.is_empty() {
                self.search_generation += 1;
                let generation = self.search_generation;
                let (tx, rx) = std::sync::mpsc::channel();
                self.search_rx = Some(rx);
                let root = key.1.clone();
                let needle = key.0.clone();
                let show_hidden = self.show_hidden;
                let ctx_holder = Arc::clone(&self.egui_ctx);
                std::thread::spawn(move || {
                    let results = fs_ops::search_recursive(&root, &needle, show_hidden, 5000);
                    let _ = tx.send((generation, results));
                    if let Ok(holder) = ctx_holder.lock() {
                        if let Some(ctx) = holder.as_ref() {
                            ctx.request_repaint();
                        }
                    }
                });
            }
        }
    }

    fn visible_entries(&mut self) -> Rc<Vec<Rc<Entry>>> {
        let key = (
            self.entries_version,
            format!("{}|{}", self.search, self.recursive_search),
            self.show_hidden,
            self.sort_by,
            self.ascending,
        );
        if let Some((cached_key, cached)) = &self.visible_cache {
            if *cached_key == key {
                return Rc::clone(cached);
            }
        }
        let needle = self.search.trim().to_lowercase();
        let source: &[Rc<Entry>] = if self.recursive_search && !needle.is_empty() {
            match &self.search_results {
                Some(results) => results,
                None => &self.entries,
            }
        } else {
            &self.entries
        };
        let mut visible: Vec<Rc<Entry>> = source
            .iter()
            .filter(|e| self.show_hidden || !e.name().starts_with('.'))
            .filter(|e| needle.is_empty() || e.name_lower.contains(&needle))
            .cloned()
            .collect();
        let sort_by = self.sort_by;
        let ascending = self.ascending;
        visible.sort_by(|a, b| {
            // Pastas sempre primeiro, independente da direção.
            match b.is_dir.cmp(&a.is_dir) {
                Ordering::Equal => {}
                other => return other,
            }
            let ord = match sort_by {
                SortBy::Name => fs_ops::natural_cmp(&a.name_lower, &b.name_lower),
                SortBy::Size => a.size.cmp(&b.size),
                SortBy::Modified => a.modified.cmp(&b.modified),
                SortBy::Type => a
                    .extension()
                    .chars()
                    .flat_map(char::to_lowercase)
                    .cmp(b.extension().chars().flat_map(char::to_lowercase))
                    .then_with(|| fs_ops::natural_cmp(&a.name_lower, &b.name_lower)),
            };
            if ascending {
                ord
            } else {
                ord.reverse()
            }
        });
        let visible = Rc::new(visible);
        self.visible_cache = Some((key, Rc::clone(&visible)));
        visible
    }

    fn selected_entry(&self) -> Option<Rc<Entry>> {
        let sel = self.primary_selected()?;
        self.entries.iter().find(|e| &e.path == sel).cloned()
    }

    fn primary_selected(&self) -> Option<&PathBuf> {
        match &self.anchor {
            Some(a) if self.selected.contains(a) => Some(a),
            _ => self.selected.iter().next(),
        }
    }

    fn select_only(&mut self, path: PathBuf) {
        self.anchor = Some(path.clone());
        self.selected = HashSet::from([path]);
    }

    fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Caminhos sobre os quais uma acao do menu atua: a selecao inteira
    /// se o item clicado faz parte dela, senao so ele.
    fn action_paths(&self, entry: &Entry) -> Vec<PathBuf> {
        if self.selected.contains(&entry.path) && self.selected.len() > 1 {
            let mut paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            paths.sort();
            paths
        } else {
            vec![entry.path.clone()]
        }
    }

    /// Clique numa linha/cartao com modificadores (Ctrl alterna,
    /// Shift seleciona o intervalo a partir da ancora).
    fn click_select(&mut self, visible: &[Rc<Entry>], index: usize, modifiers: egui::Modifiers) {
        let path = visible[index].path.clone();
        if modifiers.shift {
            if let Some(anchor) = self.anchor.clone() {
                if let Some(start) = visible.iter().position(|e| e.path == anchor) {
                    let (lo, hi) = (start.min(index), start.max(index));
                    if !modifiers.ctrl {
                        self.selected.clear();
                    }
                    for e in &visible[lo..=hi] {
                        self.selected.insert(e.path.clone());
                    }
                    return;
                }
            }
            self.select_only(path);
        } else if modifiers.ctrl {
            if !self.selected.remove(&path) {
                self.selected.insert(path.clone());
            }
            self.anchor = Some(path);
        } else {
            self.select_only(path);
        }
    }

    /// Clique duplo próprio (mesmo item em até 450 ms). O double_clicked
    /// do egui depende do id do widget, que pode mudar quando painéis
    /// aparecem/somem — aí o clique duplo some sem explicação.
    fn register_click(&mut self, path: &Path, now: f64) -> bool {
        let is_double = matches!(
            &self.last_click,
            Some((last_path, last_time)) if last_path == path && now - last_time <= 0.45
        );
        self.last_click = if is_double {
            None
        } else {
            Some((path.to_path_buf(), now))
        };
        is_double
    }

    fn apps_for(&mut self, entry: &Entry) -> Vec<fs_ops::DesktopApp> {
        if entry.is_dir {
            return Vec::new();
        }
        let ext = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some((cached_ext, apps)) = &self.apps_cache {
            if *cached_ext == ext {
                return apps.clone();
            }
        }
        let dirs = self
            .applications_dirs
            .clone()
            .unwrap_or_else(fs_ops::applications_dirs);
        let apps = fs_ops::apps_for_file(&entry.path, &dirs);
        self.apps_cache = Some((ext, apps.clone()));
        apps
    }

    fn open_with(&mut self, path: &Path, exec: &str, app_name: &str) {
        let parts = fs_ops::split_exec(exec, path);
        if parts.is_empty() {
            self.error = Some("Comando vazio.".to_owned());
            return;
        }
        match clean_command(&parts[0])
            .args(&parts[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(_) => {
                self.status = format!(
                    "Abrindo {} com {app_name}...",
                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                );
            }
            Err(e) => {
                self.error = Some(format!("Não foi possível abrir com {app_name}: {e}"));
            }
        }
    }

    fn open_entry(&mut self, entry: &Entry) {
        if entry.is_dir {
            self.navigate(entry.path.clone());
            return;
        }
        let candidates: Vec<Vec<String>> = match &self.opener_cmd {
            Some(cmd) => vec![vec![cmd.clone()]],
            None => vec![
                vec!["xdg-open".to_owned()],
                vec!["gio".to_owned(), "open".to_owned()],
                vec!["kde-open".to_owned()],
                vec!["exo-open".to_owned()],
            ],
        };
        let path = entry.path.clone();
        let name = entry.name().into_owned();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        self.open_rx = Some(rx);
        self.status = format!("Abrindo {name}...");
        std::thread::spawn(move || {
            let mut last_error = String::new();
            for candidate in candidates {
                match clean_command(&candidate[0])
                    .args(&candidate[1..])
                    .arg(&path)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    Ok(mut child) => match child.wait() {
                        Ok(status) if status.success() => return,
                        Ok(status) => {
                            last_error = format!("{} saiu com {status}", candidate[0]);
                        }
                        Err(e) => last_error = format!("{}: {e}", candidate[0]),
                    },
                    Err(e) => last_error = format!("{}: {e}", candidate[0]),
                }
            }
            let _ = tx.send(format!(
                "Não foi possível abrir {name}. Nenhum abridor funcionou ({last_error}). Verifique se há um programa padrão para este tipo de arquivo."
            ));
        });
    }

    fn open_terminal(&mut self) {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(term) = &self.terminal_cmd {
            candidates.push(term.clone());
        }
        if let Ok(term) = std::env::var("TERMINAL") {
            if !term.is_empty() {
                candidates.push(term);
            }
        }
        // Terminais de todos os ambientes: KDE, GNOME, Xfce, MATE, LXQt,
        // Cinnamon, Deepin, Pantheon e os independentes.
        for term in [
            "xdg-terminal-exec",
            "kitty",
            "alacritty",
            "foot",
            "wezterm",
            "ghostty",
            "konsole",
            "gnome-terminal",
            "ptyxis",
            "kgx",
            "tilix",
            "xfce4-terminal",
            "mate-terminal",
            "lxterminal",
            "qterminal",
            "deepin-terminal",
            "pantheon-terminal",
            "st",
            "xterm",
        ] {
            candidates.push(term.to_owned());
        }
        for term in candidates {
            if clean_command(&term).current_dir(&self.current).spawn().is_ok() {
                self.status = format!("Terminal aberto em {}", self.current.display());
                return;
            }
        }
        self.error = Some(
            "Nenhum terminal encontrado. Defina a variavel TERMINAL com o seu terminal preferido."
                .to_owned(),
        );
    }

    fn paste(&mut self) {
        let Some((sources, cut)) = self.clipboard.clone() else {
            return;
        };
        let dest_dir = self.current.clone();
        if self.transfer(&sources, &dest_dir, cut) && cut {
            self.clipboard = None;
        }
    }

    /// Copia/move varios itens para uma pasta. Mover no mesmo disco e
    /// instantaneo (rename); o resto vai para o trabalho em segundo plano.
    /// Devolve true se algo foi transferido ou enfileirado.
    fn transfer(&mut self, sources: &[PathBuf], dest_dir: &Path, cut: bool) -> bool {
        let mut job_items: Vec<(PathBuf, PathBuf, bool)> = Vec::new();
        let mut moved: Vec<PathBuf> = Vec::new();
        let mut moved_pairs: Vec<(PathBuf, PathBuf)> = Vec::new();
        for src in sources {
            if !src.exists() {
                self.error = Some(format!("{} não existe mais.", src.display()));
                continue;
            }
            if cut && src.parent() == Some(dest_dir) {
                continue; // ja esta nesta pasta
            }
            if src.is_dir() && dest_dir.starts_with(src) {
                self.error = Some("Não dá para colar uma pasta dentro dela mesma.".to_owned());
                continue;
            }
            let name = src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "item".to_owned());
            let destination = fs_ops::unique_destination(dest_dir, &name);
            if cut && fs::rename(src, &destination).is_ok() {
                moved_pairs.push((src.clone(), destination.clone()));
                moved.push(destination);
            } else {
                job_items.push((src.clone(), destination, cut));
            }
        }
        if !moved.is_empty() {
            self.undo_stack.push(Undo::Move(moved_pairs));
            self.status = if moved.len() == 1 {
                format!("Movido para {}", moved[0].display())
            } else {
                format!("Movidos {} itens", moved.len())
            };
            self.reload();
            self.anchor = moved.first().cloned();
            self.selected = moved.into_iter().collect();
        }
        if !job_items.is_empty() {
            let verb = if cut { "Movendo" } else { "Copiando" };
            self.start_copy_jobs(job_items, verb);
            return true;
        }
        !self.selected.is_empty() || cut
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Navigate(path) => self.navigate(path),
            Action::Open(entry) => self.open_entry(&entry),
            Action::Back => self.go_history(-1),
            Action::Forward => self.go_history(1),
            Action::Up => {
                if let Some(parent) = self.current.parent().map(|p| p.to_path_buf()) {
                    self.navigate(parent);
                }
            }
            Action::Refresh => {
                self.reload();
                self.status = "Atualizado.".to_owned();
            }
            Action::NewFolder => self.open_dialog(Dialog::NewFolder, "Nova pasta"),
            Action::NewFile => self.open_dialog(Dialog::NewFile, "novo-arquivo.txt"),
            Action::Rename(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.open_dialog(Dialog::Rename(path), &name);
            }
            Action::Delete(paths) => {
                self.dialog = Dialog::Delete(paths);
            }
            Action::Copy(paths) => {
                self.status = if paths.len() == 1 {
                    format!("Copiado: {}", paths[0].display())
                } else {
                    format!("Copiados {} itens", paths.len())
                };
                self.clipboard = Some((paths, false));
            }
            Action::Cut(paths) => {
                self.status = if paths.len() == 1 {
                    format!("Recortado: {}", paths[0].display())
                } else {
                    format!("Recortados {} itens", paths.len())
                };
                self.clipboard = Some((paths, true));
            }
            Action::Paste => self.paste(),
            Action::Duplicate(paths) => {
                let items: Vec<(PathBuf, PathBuf, bool)> = paths
                    .into_iter()
                    .filter_map(|path| {
                        let parent = path.parent()?.to_path_buf();
                        let name = path.file_name()?.to_string_lossy().into_owned();
                        let destination = fs_ops::unique_destination(&parent, &name);
                        Some((path, destination, false))
                    })
                    .collect();
                self.start_copy_jobs(items, "Duplicando");
            }
            Action::CopyPath(paths) => {
                let text = paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                ctx.copy_text(text);
                self.status = if paths.len() == 1 {
                    "Caminho copiado.".to_owned()
                } else {
                    format!("{} caminhos copiados.", paths.len())
                };
            }
            Action::OpenTerminal => self.open_terminal(),
            Action::OpenWith(path, exec) => {
                let name = exec.split_whitespace().next().unwrap_or("programa").to_owned();
                self.open_with(&path, &exec, &name);
            }
            Action::OpenWithCustom(path) => {
                self.open_with_search.clear();
                self.open_with_cmd.clear();
                self.dialog = Dialog::OpenWith(path);
                self.dialog_input = String::new();
                self.dialog_focus_pending = true;
            }
            Action::OpenTerminalIn(path) => {
                let previous = self.current.clone();
                self.current = path;
                self.open_terminal();
                self.current = previous;
            }
            Action::Compress(paths, tar_gz) => self.compress(paths, tar_gz),
            Action::Extract(path) => self.extract_archive(path),
            Action::PasteInto(path) => {
                let previous = self.current.clone();
                self.current = path;
                self.paste();
                self.current = previous;
            }
            Action::AddFavorite(path) => {
                if !self.favorites.contains(&path) {
                    self.favorites.push(path);
                    save_favorites(&self.config_dir, &self.favorites);
                    self.status = "Pasta adicionada aos favoritos.".to_owned();
                }
            }
            Action::RemoveFavorite(path) => {
                self.favorites.retain(|p| p != &path);
                save_favorites(&self.config_dir, &self.favorites);
            }
            Action::UndoTrash => {
                match self.undo_stack.pop() {
                    Some(Undo::Trash(items)) => {
                        let mut restored = 0usize;
                        let mut failed: Vec<(PathBuf, PathBuf)> = Vec::new();
                        for (original, trashed) in items {
                            let parent = original.parent().map(|p| p.to_path_buf());
                            match parent {
                                Some(parent) if parent.is_dir() => {
                                    let name = original
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_default();
                                    let destination =
                                        fs_ops::unique_destination(&parent, &name);
                                    let result = fs::rename(&trashed, &destination)
                                        .map_err(|e| e.to_string())
                                        .or_else(|_| {
                                            fs_ops::copy_recursive(&trashed, &destination)
                                                .and_then(|_| {
                                                    fs_ops::remove_recursive(&trashed)
                                                })
                                        });
                                    match result {
                                        Ok(()) => restored += 1,
                                        Err(e) => {
                                            self.error =
                                                Some(format!("Falha ao restaurar: {e}"));
                                            failed.push((original, trashed));
                                        }
                                    }
                                }
                                _ => {
                                    self.error = Some(
                                        "A pasta original não existe mais.".to_owned(),
                                    );
                                    failed.push((original, trashed));
                                }
                            }
                        }
                        if !failed.is_empty() {
                            self.undo_stack.push(Undo::Trash(failed));
                        }
                        if restored > 0 {
                            self.status = if restored == 1 {
                                "Restaurado da lixeira.".to_owned()
                            } else {
                                format!("Restaurados {restored} itens da lixeira.")
                            };
                            self.reload();
                        }
                    }
                    Some(Undo::Move(pairs)) => {
                        let mut restored = 0usize;
                        for (original, current) in pairs.into_iter().rev() {
                            if !current.exists() || original.exists() {
                                continue;
                            }
                            let result = fs::rename(&current, &original)
                                .map_err(|e| e.to_string())
                                .or_else(|_| {
                                    fs_ops::copy_recursive(&current, &original)
                                        .and_then(|_| fs_ops::remove_recursive(&current))
                                });
                            match result {
                                Ok(()) => restored += 1,
                                Err(e) => {
                                    self.error =
                                        Some(format!("Falha ao desfazer: {e}"));
                                }
                            }
                        }
                        if restored > 0 {
                            self.status = "Desfeito.".to_owned();
                            self.reload();
                        }
                    }
                    None => {}
                }
            }
        }
    }

    fn open_dialog(&mut self, dialog: Dialog, initial: &str) {
        self.dialog = dialog;
        self.dialog_input = initial.to_owned();
        self.dialog_focus_pending = true;
    }

    fn confirm_dialog(&mut self) {
        let name = self.dialog_input.trim().to_owned();
        match self.dialog.clone() {
            Dialog::None => {}
            Dialog::NewFolder | Dialog::NewFile => {
                if let Err(e) = validate_name(&name) {
                    self.error = Some(e);
                    return;
                }
                let destination = self.current.join(&name);
                if destination.exists() {
                    self.error = Some(format!("Já existe um item chamado \"{name}\" aqui."));
                    return;
                }
                let result = if matches!(self.dialog, Dialog::NewFolder) {
                    fs::create_dir(&destination)
                } else {
                    fs::File::create_new(&destination).map(|_| ())
                };
                match result {
                    Ok(()) => {
                        self.dialog = Dialog::None;
                        self.reload();
                        self.select_only(destination);
                        self.status = format!("Criado: {name}");
                    }
                    Err(e) => self.error = Some(format!("Não foi possível criar: {e}")),
                }
            }
            Dialog::Rename(path) => {
                if let Err(e) = validate_name(&name) {
                    self.error = Some(e);
                    return;
                }
                let Some(parent) = path.parent().map(|p| p.to_path_buf()) else {
                    return;
                };
                let destination = parent.join(&name);
                if destination != path && destination.exists() {
                    self.error = Some(format!("Já existe um item chamado \"{name}\" aqui."));
                    return;
                }
                match fs::rename(&path, &destination) {
                    Ok(()) => {
                        if destination != path {
                            self.undo_stack
                                .push(Undo::Move(vec![(path.clone(), destination.clone())]));
                        }
                        self.dialog = Dialog::None;
                        self.reload();
                        self.select_only(destination);
                        self.status = format!("Renomeado para {name}");
                    }
                    Err(e) => self.error = Some(format!("Não foi possível renomear: {e}")),
                }
            }
            Dialog::Delete(paths) => {
                let mut trashed_items: Vec<(PathBuf, PathBuf)> = Vec::new();
                let mut first_error: Option<String> = None;
                for path in &paths {
                    match fs_ops::move_to_trash_in(path, self.trash_root.as_deref()) {
                        Ok(trashed) => trashed_items.push((path.clone(), trashed)),
                        Err(e) => {
                            if first_error.is_none() {
                                first_error = Some(e);
                            }
                        }
                    }
                }
                self.dialog = Dialog::None;
                if !trashed_items.is_empty() {
                    let count = trashed_items.len();
                    self.undo_stack.push(Undo::Trash(trashed_items));
                    self.clear_selection();
                    self.reload();
                    self.status = if count == 1 {
                        "Movido para a lixeira.".to_owned()
                    } else {
                        format!("{count} itens movidos para a lixeira.")
                    };
                }
                if let Some(e) = first_error {
                    self.error = Some(format!("Não foi possível mover para a lixeira: {e}"));
                }
            }
            Dialog::OpenWith(path) => {
                if name.is_empty() {
                    self.error = Some("Digite o nome do programa.".to_owned());
                    return;
                }
                self.dialog = Dialog::None;
                self.open_with(&path, &name, &name);
            }
        }
    }

    fn go_to_typed_path(&mut self) {
        let raw = self.path_input.trim().to_owned();
        if raw.is_empty() {
            self.editing_path = false;
            return;
        }
        let expanded = if raw == "~" {
            fs_ops::home_dir()
        } else if let Some(rest) = raw.strip_prefix("~/") {
            fs_ops::home_dir().join(rest)
        } else {
            let p = PathBuf::from(&raw);
            if p.is_absolute() {
                p
            } else {
                self.current.join(p)
            }
        };
        if expanded.is_dir() {
            self.navigate(expanded);
        } else if expanded.exists() {
            if let Some(parent) = expanded.parent().map(|p| p.to_path_buf()) {
                self.navigate(parent);
                self.select_only(expanded);
            }
        } else {
            self.error = Some(format!("Caminho não encontrado: {}", expanded.display()));
        }
    }

    #[allow(dead_code)]
    fn places(&self) -> Vec<(String, PathBuf)> {
        compute_places()
    }

    fn keyboard(&mut self, ctx: &egui::Context, action: &mut Option<Action>, visible: &[Rc<Entry>]) {
        let focused = ctx.memory(|m| m.focused());
        let typing = matches!(
            focused,
            Some(id) if id == Id::new("search") || id == Id::new("path_input") || id == Id::new("dialog_input")
        );
        let (ctrl_l, ctrl_f, ctrl_h, f5, alt_left, alt_right, alt_up, backspace, delete, f2, enter, escape, ctrl_c, ctrl_x, ctrl_v, ctrl_t, ctrl_w, ctrl_tab, ctrl_alt_t, f3, ctrl_d, ctrl_z, ctrl_a, shift_held, down, up, right, left, page_down, page_up, home_key, end_key) =
            ctx.input(|i| {
                let ctrl = i.modifiers.ctrl;
                (
                    ctrl && i.key_pressed(Key::L),
                    ctrl && i.key_pressed(Key::F),
                    ctrl && i.key_pressed(Key::H),
                    i.key_pressed(Key::F5),
                    i.modifiers.alt && i.key_pressed(Key::ArrowLeft),
                    i.modifiers.alt && i.key_pressed(Key::ArrowRight),
                    i.modifiers.alt && i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::Backspace),
                    i.key_pressed(Key::Delete),
                    i.key_pressed(Key::F2),
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Escape),
                    ctrl && i.key_pressed(Key::C),
                    ctrl && i.key_pressed(Key::X),
                    ctrl && i.key_pressed(Key::V),
                    ctrl && !i.modifiers.alt && i.key_pressed(Key::T),
                    ctrl && i.key_pressed(Key::W),
                    ctrl && i.key_pressed(Key::Tab),
                    ctrl && i.modifiers.alt && i.key_pressed(Key::T),
                    i.key_pressed(Key::F3),
                    ctrl && i.key_pressed(Key::D),
                    ctrl && i.key_pressed(Key::Z),
                    ctrl && i.key_pressed(Key::A),
                    i.modifiers.shift,
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::PageDown),
                    i.key_pressed(Key::PageUp),
                    i.key_pressed(Key::Home),
                    i.key_pressed(Key::End),
                )
            });

        if escape {
            if self.dialog != Dialog::None {
                self.dialog = Dialog::None;
            } else if self.editing_path {
                self.editing_path = false;
            } else if !self.search.is_empty() {
                self.search.clear();
            } else {
                self.clear_selection();
            }
            return;
        }
        if ctrl_l {
            self.path_input = self.current.display().to_string();
            self.editing_path = true;
            ctx.memory_mut(|m| m.request_focus(Id::new("path_input")));
            return;
        }
        if ctrl_f {
            ctx.memory_mut(|m| m.request_focus(Id::new("search")));
            return;
        }
        if typing {
            return;
        }
        if ctrl_h {
            self.show_hidden = !self.show_hidden;
        } else if f5 {
            *action = Some(Action::Refresh);
        } else if alt_left || backspace {
            *action = Some(Action::Back);
        } else if alt_right {
            *action = Some(Action::Forward);
        } else if alt_up {
            *action = Some(Action::Up);
        } else if ctrl_t {
            let path = self.current.clone();
            self.new_tab(path);
        } else if ctrl_w {
            let index = self.active_tab;
            self.close_tab(index);
        } else if ctrl_tab {
            self.sync_tabs();
            if !self.tabs.is_empty() {
                let next = (self.active_tab + 1) % self.tabs.len();
                self.switch_tab(next);
            }
        } else if f3 {
            self.toggle_dual_pane();
        } else if ctrl_alt_t {
            *action = Some(Action::OpenTerminal);
        } else if ctrl_v {
            *action = Some(Action::Paste);
        } else if ctrl_z && !self.undo_stack.is_empty() {
            *action = Some(Action::UndoTrash);
        } else if ctrl_a {
            self.selected = visible.iter().map(|e| e.path.clone()).collect();
            if self.anchor.is_none() {
                self.anchor = visible.first().map(|e| e.path.clone());
            }
        } else if ctrl_d {
            if !self.selected.is_empty() {
                let mut paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
                paths.sort();
                *action = Some(Action::Duplicate(paths));
            }
        } else if down || up || right || left || page_down || page_up || home_key || end_key {
            let columns = if self.view == ViewMode::Grid {
                self.grid_columns.max(1) as isize
            } else {
                1
            };
            let page = if self.view == ViewMode::Grid { columns * 4 } else { 20 };
            let delta = if home_key {
                isize::MIN / 2
            } else if end_key {
                isize::MAX / 2
            } else if page_down {
                page
            } else if page_up {
                -page
            } else if down {
                columns
            } else if up {
                -columns
            } else if right {
                1
            } else {
                -1
            };
            self.move_selection(visible, delta, shift_held);
        } else if !self.selected.is_empty() {
            let mut paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            paths.sort();
            if delete {
                *action = Some(Action::Delete(paths));
            } else if f2 {
                if let Some(sel) = self.primary_selected().cloned() {
                    *action = Some(Action::Rename(sel));
                }
            } else if ctrl_c {
                *action = Some(Action::Copy(paths));
            } else if ctrl_x {
                *action = Some(Action::Cut(paths));
            } else if enter {
                if let Some(entry) = self.selected_entry() {
                    *action = Some(Action::Open(entry));
                }
            }
        }
    }

    fn move_selection(&mut self, visible: &[Rc<Entry>], delta: isize, extend: bool) {
        if visible.is_empty() {
            return;
        }
        let current_index = self
            .primary_selected()
            .and_then(|sel| visible.iter().position(|e| &e.path == sel));
        let next = match current_index {
            Some(index) => (index as isize)
                .saturating_add(delta)
                .clamp(0, visible.len() as isize - 1) as usize,
            None => {
                if delta < 0 {
                    visible.len() - 1
                } else {
                    0
                }
            }
        };
        if extend {
            // Shift+setas: estende a selecao a partir da ancora.
            let anchor_index = self
                .anchor
                .as_ref()
                .and_then(|a| visible.iter().position(|e| &e.path == a))
                .unwrap_or(next);
            if self.anchor.is_none() {
                self.anchor = Some(visible[anchor_index].path.clone());
            }
            let (lo, hi) = (anchor_index.min(next), anchor_index.max(next));
            self.selected = visible[lo..=hi].iter().map(|e| e.path.clone()).collect();
        } else {
            self.select_only(visible[next].path.clone());
        }
        // Rola só o necessário para a seleção ficar visível.
        match self.view {
            ViewMode::List => {
                let top = next as f32 * 38.0;
                if top < self.list_offset {
                    self.list_offset = top;
                } else if top + 38.0 > self.list_offset + self.list_viewport_h {
                    self.list_offset = top + 38.0 - self.list_viewport_h;
                }
            }
            ViewMode::Grid => {
                let columns = self.grid_columns.max(1);
                let top = (next / columns) as f32 * 138.0;
                if top < self.grid_offset {
                    self.grid_offset = top;
                } else if top + 138.0 > self.grid_offset + self.grid_viewport_h {
                    self.grid_offset = top + 138.0 - self.grid_viewport_h;
                }
            }
        }
    }


    fn sidebar_rail(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        ui.add_space(2.0);
        let mut items: Vec<(String, PathBuf)> = self.places_cache.clone();
        for mount in self.mounts.clone() {
            items.push((
                mount.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                mount,
            ));
        }
        for favorite in self.favorites.clone() {
            items.push((
                favorite.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                favorite,
            ));
        }
        for (label, path) in items {
            let is_current = path == self.current;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
            let painter = ui.painter().clone();
            if is_current {
                painter.rect_filled(rect, 10.0, c_selected_bg());
            } else if response.hovered() {
                painter.rect_filled(rect, 10.0, c_hover());
            }
            let entry = Entry::folder(path.clone());
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(26.0));
            icon::draw_in(&painter, icon_rect, &entry);
            self.drop_targets.push((rect, path.clone()));
            if response.clicked() {
                *action = Some(Action::Navigate(path.clone()));
            }
            let fav_path = path.clone();
            let is_fav = self.favorites.contains(&path);
            if is_fav {
                response.context_menu(|ui| {
                    if ui.button("Remover dos favoritos").clicked() {
                        *action = Some(Action::RemoveFavorite(fav_path.clone()));
                        ui.close_menu();
                    }
                });
            }
            response.on_hover_text(label);
            ui.add_space(4.0);
        }
        let already = self.favorites.contains(&self.current);
        if ui
            .add_enabled(
                !already,
                egui::Button::new("+").min_size(Vec2::new(ui.available_width(), 40.0)),
            )
            .on_hover_text("Favoritar pasta atual")
            .clicked()
        {
            *action = Some(Action::AddFavorite(self.current.clone()));
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {

        // Marca do app
        ui.horizontal(|ui| {
            let logo = Entry::folder(self.current.clone());
            icon::draw(ui, &logo, 32.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Explora").size(18.0).strong().color(c_text()));
                ui.label(RichText::new(concat!("arquivos · v", env!("CARGO_PKG_VERSION"))).small().color(c_faint()));
            });
        });
        ui.add_space(10.0);

        ui.label(RichText::new("LOCAIS").small().strong().color(c_faint()));
        ui.add_space(4.0);
        for (label, path) in self.places_cache.clone() {
            let is_current = path == self.current;
            let response = place_row(ui, &label, &path, is_current);
            self.drop_targets.push((response.rect, path.clone()));
            if response.clicked() {
                *action = Some(Action::Navigate(path.clone()));
            }
        }

        if !self.mounts.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("DISPOSITIVOS").small().strong().color(c_faint()));
            ui.add_space(4.0);
            for mount in self.mounts.clone() {
                let label = mount
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| mount.display().to_string());
                let response = place_row(ui, &label, &mount, mount == self.current);
                self.drop_targets.push((response.rect, mount.clone()));
                if response.clicked() {
                    *action = Some(Action::Navigate(mount.clone()));
                }
                response.on_hover_text(mount.display().to_string());
            }
        }

        ui.add_space(10.0);
        ui.label(RichText::new("FAVORITOS").small().strong().color(c_faint()));
        ui.add_space(4.0);
        if self.favorites.is_empty() {
            ui.label(RichText::new("Nenhuma pasta favoritada.").color(c_muted()));
            ui.add_space(2.0);
        }
        for favorite in self.favorites.clone() {
            let label = favorite
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| favorite.display().to_string());
            let response = place_row(ui, &label, &favorite, favorite == self.current);
            self.drop_targets.push((response.rect, favorite.clone()));
            if response.clicked() {
                *action = Some(Action::Navigate(favorite.clone()));
            }
            let fav = favorite.clone();
            response.context_menu(|ui| {
                if ui.button("Remover dos favoritos").clicked() {
                    *action = Some(Action::RemoveFavorite(fav.clone()));
                    ui.close_menu();
                }
            });
        }
        ui.add_space(6.0);
        let already = self.favorites.contains(&self.current);
        if ui
            .add_enabled(
                !already,
                egui::Button::new("Favoritar pasta atual")
                    .min_size(Vec2::new(ui.available_width(), 34.0)),
            )
            .clicked()
        {
            *action = Some(Action::AddFavorite(self.current.clone()));
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);
        if !self.recents.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("RECENTES").small().strong().color(c_faint()));
            ui.add_space(4.0);
            for recent in self.recents.clone() {
                let label = recent
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| recent.display().to_string());
                let response = place_row(ui, &label, &recent, false);
                if response.clicked() {
                    if recent.is_dir() {
                        *action = Some(Action::Navigate(recent.clone()));
                    } else if let Some(parent) = recent.parent() {
                        *action = Some(Action::Navigate(parent.to_path_buf()));
                    }
                }
                response.on_hover_text(recent.display().to_string());
            }
        }
        if let Some(free) = self.free_cache {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Livre aqui:").color(c_muted()));
                ui.label(
                    RichText::new(fs_ops::human_size(free))
                        .strong()
                        .color(c_text()),
                );
            });
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        ui.spacing_mut().interact_size.y = 36.0;
        ui.horizontal(|ui| {
            if nav_button(ui, NavIcon::Back, self.history_index > 0, "Voltar (Alt+Esquerda)")
                .clicked()
            {
                *action = Some(Action::Back);
            }
            if nav_button(
                ui,
                NavIcon::Forward,
                self.history_index + 1 < self.history.len(),
                "Avançar (Alt+Direita)",
            )
            .clicked()
            {
                *action = Some(Action::Forward);
            }
            if nav_button(ui, NavIcon::Up, self.current.parent().is_some(), "Subir (Alt+Cima)")
                .clicked()
            {
                *action = Some(Action::Up);
            }
            if nav_button(ui, NavIcon::Refresh, true, "Atualizar (F5)").clicked() {
                *action = Some(Action::Refresh);
            }

            if self.editing_path {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.path_input)
                        .id(Id::new("path_input"))
                        .desired_width(440.0)
                        .hint_text("/home/usuario/Downloads"),
                );
                if self.path_focus_pending {
                    response.request_focus();
                    self.path_focus_pending = false;
                }
                if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.go_to_typed_path();
                }
                if ui
                    .add(egui::Button::new(RichText::new("Ir").color(Color32::WHITE)).fill(c_primary()))
                    .clicked()
                {
                    self.go_to_typed_path();
                }
                if ui.button("Cancelar").clicked() {
                    self.editing_path = false;
                }
            } else {
                // Breadcrumb numa cápsula, como Nautilus/Dolphin
                let breadcrumb_max = (ui.available_width() - 110.0).max(160.0);
                egui::Frame::new()
                    .fill(c_bg())
                    .stroke(egui::Stroke::new(1.0_f32, c_border()))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().interact_size.y = 24.0;
                        ui.set_max_width(breadcrumb_max);
                        egui::ScrollArea::horizontal()
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let mut ancestors: Vec<PathBuf> =
                                self.current.ancestors().map(|p| p.to_path_buf()).collect();
                            ancestors.reverse();
                            for (i, ancestor) in ancestors.iter().enumerate() {
                                if i > 0 {
                                    ui.label(RichText::new("›").color(c_faint()));
                                }
                                let label = if ancestor.as_path() == Path::new("/") {
                                    "Raiz".to_owned()
                                } else {
                                    ancestor
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| ancestor.display().to_string())
                                };
                                let is_last = i + 1 == ancestors.len();
                                let text = if is_last {
                                    RichText::new(label).strong().color(Color32::WHITE)
                                } else {
                                    RichText::new(label).color(c_muted())
                                };
                                if ui.selectable_label(is_last, text).clicked() && !is_last {
                                    *action = Some(Action::Navigate(ancestor.clone()));
                                }
                            }
                        });
                            });
                    });
                if ui.button("Caminho").on_hover_text("Digitar caminho (Ctrl+L)").clicked() {
                    self.path_input = self.current.display().to_string();
                    self.editing_path = true;
                    self.path_focus_pending = true;
                }
            }
        });

        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .id(Id::new("search"))
                    .desired_width(250.0)
                    .margin(egui::Margin::symmetric(10, 9))
                    .hint_text("Buscar nesta pasta"),
            );
            if !self.search.is_empty() && ui.button("Limpar").clicked() {
                self.search.clear();
            }

            // Controle segmentado Lista | Grade
            egui::Frame::new()
                .fill(c_bg())
                .stroke(egui::Stroke::new(1.0_f32, c_border()))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(4, 6))
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 24.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui
                            .selectable_label(self.view == ViewMode::List, "Lista")
                            .clicked()
                        {
                            self.view = ViewMode::List;
                        }
                        if ui
                            .selectable_label(self.view == ViewMode::Grid, "Grade")
                            .clicked()
                        {
                            self.view = ViewMode::Grid;
                        }
                    });
                });

            egui::ComboBox::from_id_salt("ordenar")
                .selected_text(format!("Ordenar: {}", self.sort_by.label()))
                .show_ui(ui, |ui| {
                    for option in [SortBy::Name, SortBy::Size, SortBy::Modified, SortBy::Type] {
                        ui.selectable_value(&mut self.sort_by, option, option.label());
                    }
                });
            if ui
                .button(if self.ascending { "Crescente" } else { "Decrescente" })
                .on_hover_text("Inverter a ordem")
                .clicked()
            {
                self.ascending = !self.ascending;
            }
            ui.checkbox(&mut self.show_hidden, "Ocultos");

            ui.separator();
            if ui.button("Nova pasta").clicked() {
                *action = Some(Action::NewFolder);
            }
            if ui.button("Novo arquivo").clicked() {
                *action = Some(Action::NewFile);
            }
            if ui
                .add_enabled(self.clipboard.is_some(), egui::Button::new("Colar"))
                .on_hover_text("Ctrl+V")
                .clicked()
            {
                *action = Some(Action::Paste);
            }
            if ui.button("Terminal aqui").on_hover_text("Ctrl+Alt+T").clicked() {
                *action = Some(Action::OpenTerminal);
            }
        });
    }

    fn entry_context_menu(
        ui: &mut egui::Ui,
        entry: &Rc<Entry>,
        paths: &[PathBuf],
        apps: &[fs_ops::DesktopApp],
        can_paste: bool,
        action: &mut Option<Action>,
    ) {
        let many = paths.len() > 1;
        let suffix = if many {
            format!(" ({} itens)", paths.len())
        } else {
            String::new()
        };
        ui.set_min_width(230.0);
        if ui.button(if entry.is_dir { "Abrir pasta" } else { "Abrir" }).clicked() {
            *action = Some(Action::Open(entry.clone()));
            ui.close_menu();
        }
        if !entry.is_dir {
            ui.menu_button("Abrir com...", |ui| {
                ui.set_min_width(210.0);
                if apps.is_empty() {
                    ui.weak("Nenhum programa conhecido para este tipo.");
                }
                for app in apps {
                    if ui.button(&app.name).clicked() {
                        *action = Some(Action::OpenWith(entry.path.clone(), app.exec.clone()));
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Outro programa...").clicked() {
                    *action = Some(Action::OpenWithCustom(entry.path.clone()));
                    ui.close_menu();
                }
            });
        }
        ui.separator();
        if ui.button(format!("Copiar{suffix}")).clicked() {
            *action = Some(Action::Copy(paths.to_vec()));
            ui.close_menu();
        }
        if ui.button(format!("Recortar{suffix}")).clicked() {
            *action = Some(Action::Cut(paths.to_vec()));
            ui.close_menu();
        }
        if entry.is_dir
            && ui
                .add_enabled(can_paste, egui::Button::new("Colar nesta pasta"))
                .clicked()
        {
            *action = Some(Action::PasteInto(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button(format!("Duplicar{suffix}")).clicked() {
            *action = Some(Action::Duplicate(paths.to_vec()));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Renomear").clicked() {
            *action = Some(Action::Rename(entry.path.clone()));
            ui.close_menu();
        }
        if entry.is_dir && ui.button("Favoritar pasta").clicked() {
            *action = Some(Action::AddFavorite(entry.path.clone()));
            ui.close_menu();
        }
        if entry.is_dir && ui.button("Abrir terminal aqui").clicked() {
            *action = Some(Action::OpenTerminalIn(entry.path.clone()));
            ui.close_menu();
        }
        if ui.button(if many { "Copiar caminhos" } else { "Copiar caminho" }).clicked() {
            *action = Some(Action::CopyPath(paths.to_vec()));
            ui.close_menu();
        }
        ui.separator();
        ui.menu_button(format!("Compactar{suffix}"), |ui| {
            if ui.button("Arquivo .zip").clicked() {
                *action = Some(Action::Compress(paths.to_vec(), false));
                ui.close_menu();
            }
            if ui.button("Arquivo .tar.gz").clicked() {
                *action = Some(Action::Compress(paths.to_vec(), true));
                ui.close_menu();
            }
        });
        if !many && crate::archive::is_archive(&entry.path)
            && ui.button("Descompactar aqui").clicked()
        {
            *action = Some(Action::Extract(entry.path.clone()));
            ui.close_menu();
        }
        ui.separator();
        if ui.button(format!("Mover para a lixeira{suffix}")).clicked() {
            *action = Some(Action::Delete(paths.to_vec()));
            ui.close_menu();
        }
    }

    fn background_context_menu(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        ui.set_min_width(230.0);
        if ui.button("Nova pasta").clicked() {
            *action = Some(Action::NewFolder);
            ui.close_menu();
        }
        if ui.button("Novo arquivo").clicked() {
            *action = Some(Action::NewFile);
            ui.close_menu();
        }
        if ui
            .add_enabled(self.clipboard.is_some(), egui::Button::new("Colar aqui"))
            .clicked()
        {
            *action = Some(Action::Paste);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Favoritar esta pasta").clicked() {
            *action = Some(Action::AddFavorite(self.current.clone()));
            ui.close_menu();
        }
        if ui.button("Abrir terminal aqui").clicked() {
            *action = Some(Action::OpenTerminal);
            ui.close_menu();
        }
        if ui.button("Copiar caminho da pasta").clicked() {
            *action = Some(Action::CopyPath(vec![self.current.clone()]));
            ui.close_menu();
        }
        if ui.button("Atualizar").clicked() {
            *action = Some(Action::Refresh);
            ui.close_menu();
        }
    }

    /// Clique/arrastar numa linha ou cartao (lista e grade).
    fn item_interaction(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        entry: &Rc<Entry>,
        index: usize,
        visible: &[Rc<Entry>],
        action: &mut Option<Action>,
    ) {
        self.item_rects.push((response.rect, entry.path.clone()));
        if entry.is_dir {
            self.drop_targets.push((response.rect, entry.path.clone()));
        }
        let modifiers = ui.input(|i| i.modifiers);
        if response.secondary_clicked() && !self.selected.contains(&entry.path) {
            self.select_only(entry.path.clone());
        }
        if response.drag_started() {
            if !self.selected.contains(&entry.path) {
                self.select_only(entry.path.clone());
            }
            let mut paths: Vec<PathBuf> = self.selected.iter().cloned().collect();
            paths.sort();
            self.drag_paths = paths;
            self.drag_start = ui.input(|i| i.pointer.interact_pos());
            self.dragging = false;
        }
        if response.dragged() {
            if let (Some(start), Some(pos)) =
                (self.drag_start, ui.input(|i| i.pointer.interact_pos()))
            {
                if start.distance(pos) > 6.0 {
                    self.dragging = true;
                }
            }
        }
        if response.drag_stopped() {
            if self.dragging {
                if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                    let target = self
                        .drop_targets
                        .iter()
                        .rev()
                        .find(|(rect, path)| {
                            rect.contains(pos)
                                && *path != self.current
                                && !self.drag_paths.contains(path)
                        })
                        .map(|(_, path)| path.clone());
                    if let Some(dest) = target {
                        let sources = std::mem::take(&mut self.drag_paths);
                        let copy = ui.input(|i| i.modifiers.ctrl);
                        self.transfer(&sources, &dest, !copy);
                    }
                }
            }
            self.dragging = false;
            self.drag_start = None;
            self.drag_paths.clear();
        }
        if response.clicked() {
            let plain = !modifiers.ctrl && !modifiers.shift;
            self.click_select(visible, index, modifiers);
            if plain && self.register_click(&entry.path, ui.input(|i| i.time)) {
                *action = Some(Action::Open(entry.clone()));
            }
        }
    }

    fn list_view(&mut self, ui: &mut egui::Ui, visible: &[Rc<Entry>], action: &mut Option<Action>) {
        // Cabeçalho clicável para ordenar
        let width = ui.available_width();
        let (header_rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
        let painter = ui.painter().clone();
        painter.line_segment(
            [
                Pos2::new(header_rect.left(), header_rect.bottom()),
                Pos2::new(header_rect.right(), header_rect.bottom()),
            ],
            egui::Stroke::new(1.0_f32, c_border()),
        );
        let columns = [
            ("NOME", header_rect.left() + 48.0, SortBy::Name),
            ("TAMANHO", header_rect.right() - 250.0, SortBy::Size),
            ("MODIFICADO", header_rect.right() - 140.0, SortBy::Modified),
        ];
        for (label, x, sort) in columns {
            let text = if self.sort_by == sort {
                format!("{label} {}", if self.ascending { "(cresc.)" } else { "(decresc.)" })
            } else {
                label.to_owned()
            };
            let rect = Rect::from_min_size(Pos2::new(x, header_rect.top()), Vec2::new(130.0, 26.0));
            let response = ui.interact(rect, Id::new(("coluna", label)), Sense::click());
            painter.text(
                Pos2::new(x, header_rect.center().y),
                Align2::LEFT_CENTER,
                text,
                FontId::proportional(11.5),
                if response.hovered() || self.sort_by == sort {
                    c_text()
                } else {
                    c_faint()
                },
            );
            if response.clicked() {
                if self.sort_by == sort {
                    self.ascending = !self.ascending;
                } else {
                    self.sort_by = sort;
                    self.ascending = true;
                }
            }
        }
        ui.add_space(2.0);

        // Virtualizado: só desenha as linhas visíveis na tela,
        // mesmo numa pasta com dezenas de milhares de itens.
        self.list_viewport_h = ui.available_height();
        let output = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_offset(egui::vec2(0.0, self.list_offset))
            .show_rows(ui, 38.0, visible.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for index in range {
                    let entry = &visible[index];
            let is_selected = self.selected.contains(&entry.path);
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click_and_drag());
            let painter = ui.painter().clone();
            if is_selected {
                painter.rect_filled(rect, 9.0, c_selected_bg());
                let bar = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.top() + 7.0),
                    Pos2::new(rect.left() + 3.0, rect.bottom() - 7.0),
                );
                painter.rect_filled(bar, 2.0, c_accent());
            } else if response.hovered() {
                painter.rect_filled(rect, 9.0, c_hover());
            }
            let _ = index;
            let icon_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 10.0, rect.center().y - 14.0),
                Vec2::splat(28.0),
            );
            if !entry.is_dir && thumbs::is_image(&entry.path) {
                if let Some((tex, size)) = self.thumbs.get(&entry.path) {
                    thumbs::draw_cover(&painter, icon_rect, tex, size);
                } else {
                    icon::draw_in(&painter, icon_rect, entry);
                }
            } else {
                icon::draw_in(&painter, icon_rect, entry);
            }
            let text_color = c_text();
            let name_clip = Rect::from_min_max(
                Pos2::new(rect.left() + 48.0, rect.top()),
                Pos2::new(rect.right() - 260.0, rect.bottom()),
            );
            painter.with_clip_rect(name_clip).text(
                Pos2::new(rect.left() + 48.0, rect.center().y),
                Align2::LEFT_CENTER,
                &*entry.name(),
                FontId::proportional(14.5),
                text_color,
            );
            let size_text = entry.size_label();
            painter.text(
                Pos2::new(rect.right() - 250.0, rect.center().y),
                Align2::LEFT_CENTER,
                &size_text,
                FontId::proportional(13.0),
                c_muted(),
            );
            painter.text(
                Pos2::new(rect.right() - 140.0, rect.center().y),
                Align2::LEFT_CENTER,
                &entry.date_label(),
                FontId::proportional(13.0),
                c_muted(),
            );

            self.item_interaction(ui, &response, entry, index, visible, action);
                    let entry_clone = entry.clone();
                    let paths = self.action_paths(entry);
                    let apps = self.apps_for(entry);
                    let can_paste = self.clipboard.is_some();
                    response.context_menu(|ui| {
                        Self::entry_context_menu(ui, &entry_clone, &paths, &apps, can_paste, action);
                    });
                }
            });
        self.list_offset = output.state.offset.y;
    }

    fn grid_view(&mut self, ui: &mut egui::Ui, visible: &[Rc<Entry>], action: &mut Option<Action>) {
        let columns = ((ui.available_width() / 126.0).floor() as usize).max(1);
        self.grid_columns = columns;
        self.grid_viewport_h = ui.available_height();
        let rows = visible.len().div_ceil(columns);
        // Virtualizado por linha, igual à lista.
        let output = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .scroll_offset(egui::vec2(0.0, self.grid_offset))
            .show_rows(ui, 138.0, rows, |ui, range| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for row in range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (offset, entry) in visible
                            .iter()
                            .skip(row * columns)
                            .take(columns)
                            .enumerate()
                        {
                            let index = row * columns + offset;
                let is_selected = self.selected.contains(&entry.path);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(118.0, 132.0), Sense::click_and_drag());
                let painter = ui.painter().clone();
                if is_selected {
                    painter.rect_filled(rect, 12.0, c_selected_bg());
                    painter.rect_stroke(rect, 12.0, egui::Stroke::new(1.5_f32, c_accent()), egui::StrokeKind::Inside);
                } else if response.hovered() {
                    painter.rect_filled(rect, 12.0, c_hover());
                    painter.rect_stroke(rect, 12.0, egui::Stroke::new(1.0_f32, c_border()), egui::StrokeKind::Inside);
                } else {
                    painter.rect_filled(rect, 12.0, c_card());
                    painter.rect_stroke(rect, 12.0, egui::Stroke::new(1.0_f32, c_border()), egui::StrokeKind::Inside);
                }
                if !entry.is_dir && thumbs::is_image(&entry.path) {
                    let thumb_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
                        Pos2::new(rect.right() - 6.0, rect.top() + 64.0),
                    );
                    if let Some((tex, size)) = self.thumbs.get(&entry.path) {
                        thumbs::draw_cover(&painter, thumb_rect, tex, size);
                    } else {
                        let icon_rect = Rect::from_min_size(
                            Pos2::new(rect.center().x - 28.0, rect.top() + 8.0),
                            Vec2::splat(56.0),
                        );
                        icon::draw_in(&painter, icon_rect, entry);
                    }
                } else {
                    let icon_rect = Rect::from_min_size(
                        Pos2::new(rect.center().x - 28.0, rect.top() + 8.0),
                        Vec2::splat(56.0),
                    );
                    icon::draw_in(&painter, icon_rect, entry);
                }

                let name_font = FontId::proportional(13.0);
                // Nomes muito longos: corta o meio para caber em duas linhas.
                let display_name = if entry.name().chars().count() > 20 {
                    let chars: Vec<char> = entry.name().chars().collect();
                    let head: String = chars[..9].iter().collect();
                    let tail: String = chars[chars.len() - 8..].iter().collect();
                    format!("{head}…{tail}")
                } else {
                    entry.name().into_owned()
                };
                let galley = painter.layout(
                    display_name,
                    name_font,
                    c_text(),
                    108.0,
                );
                let name_height = galley.size().y.min(34.0);
                let name_pos = Pos2::new(
                    rect.center().x - galley.size().x / 2.0,
                    rect.top() + 70.0,
                );
                painter
                    .with_clip_rect(Rect::from_min_max(
                        Pos2::new(rect.left() + 4.0, rect.top() + 68.0),
                        Pos2::new(rect.right() - 4.0, rect.top() + 68.0 + name_height + 2.0),
                    ))
                    .galley(name_pos, galley, Color32::WHITE);

                let detail = if entry.is_dir {
                    "Pasta".to_owned()
                } else {
                    entry.size_label()
                };
                painter.text(
                    Pos2::new(rect.center().x, rect.bottom() - 12.0),
                    Align2::CENTER_CENTER,
                    &detail,
                    FontId::proportional(11.5),
                    c_muted(),
                );

                self.item_interaction(ui, &response, entry, index, visible, action);
                            let entry_clone = entry.clone();
                            let paths = self.action_paths(entry);
                            let apps = self.apps_for(entry);
                            let can_paste = self.clipboard.is_some();
                            response.context_menu(|ui| {
                                Self::entry_context_menu(ui, &entry_clone, &paths, &apps, can_paste, action);
                            });
                        }
                    });
                }
            });
        self.grid_offset = output.state.offset.y;
    }

    fn details(&mut self, ui: &mut egui::Ui, entry: &Rc<Entry>, action: &mut Option<Action>) {
        let mode = match &self.meta_cache {
            Some((p, m)) if p == &entry.path => *m,
            _ => {
                let m = fs::metadata(&entry.path).ok().map(|m| m.mode());
                self.meta_cache = Some((entry.path.clone(), m));
                m
            }
        };
        ui.horizontal_top(|ui| {
            // Prévia / ícone
            ui.allocate_ui_with_layout(
                Vec2::new(182.0, 150.0),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    egui::Frame::new()
                        .fill(c_surface())
                        .stroke(egui::Stroke::new(1.0_f32, c_border()))
                        .corner_radius(14)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            if !entry.is_dir && thumbs::is_image(&entry.path) {
                                if let Some((tex, size)) = self.thumbs.get(&entry.path) {
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(156.0, 118.0),
                                        Sense::hover(),
                                    );
                                    thumbs::draw_cover(ui.painter(), rect, tex, size);
                                } else {
                                    let (rect, _) = ui
                                        .allocate_exact_size(Vec2::splat(84.0), Sense::hover());
                                    icon::draw_in(ui.painter(), rect, entry);
                                }
                            } else {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(84.0), Sense::hover());
                                icon::draw_in(ui.painter(), rect, entry);
                            }
                        });
                },
            );
            ui.add_space(10.0);
            // Informações
            ui.allocate_ui_with_layout(
                Vec2::new(340.0, 150.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.label(RichText::new(entry.name()).strong().size(17.0));
                    ui.weak(entry.type_label());
                    ui.add_space(6.0);
                    egui::Grid::new("detalhes")
                        .num_columns(2)
                        .spacing([12.0, 5.0])
                        .show(ui, |ui| {
                            ui.weak("Tamanho");
                            if entry.is_dir {
                                let count = match &self.count_cache {
                                    Some((p, c)) if p == &entry.path => *c,
                                    _ => {
                                        let c = fs::read_dir(&entry.path)
                                            .map(|r| r.count())
                                            .unwrap_or(0);
                                        self.count_cache = Some((entry.path.clone(), c));
                                        c
                                    }
                                };
                                ui.label(format!("{count} itens"));
                            } else {
                                ui.label(format!(
                                    "{} ({} bytes)",
                                    fs_ops::human_size(entry.size),
                                    entry.size
                                ));
                            }
                            ui.end_row();
                            ui.weak("Modificado");
                            ui.label(entry.date_label());
                            ui.end_row();
                            if let Some(mode) = mode {
                                ui.weak("Permissões");
                                ui.label(format!(
                                    "{} ({:o})",
                                    permission_string(mode),
                                    mode & 0o7777
                                ));
                                ui.end_row();
                            }
                            ui.weak("Caminho");
                            ui.add(
                                egui::Label::new(
                                    RichText::new(entry.path.display().to_string())
                                        .small()
                                        .monospace(),
                                )
                                .wrap(),
                            );
                            ui.end_row();
                        });
                    if entry.is_symlink {
                        if let Ok(target) = fs::read_link(&entry.path) {
                            ui.weak(format!("Aponta para: {}", target.display()));
                        }
                    }
                    if !entry.is_dir
                        && entry.size <= 64 * 1024
                        && is_text_extension(entry.extension())
                    {
                        let preview = match &self.preview_cache {
                            Some((p, text)) if p == &entry.path => text.clone(),
                            _ => {
                                let text = fs::read_to_string(&entry.path)
                                    .map(|t| t.chars().take(400).collect::<String>())
                                    .unwrap_or_default();
                                self.preview_cache = Some((entry.path.clone(), text.clone()));
                                text
                            }
                        };
                        if !preview.trim().is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(preview.lines().take(3).collect::<Vec<_>>().join("\n"))
                                    .small()
                                    .monospace()
                                    .color(c_muted()),
                            );
                        }
                    }
                },
            );
            ui.add_space(10.0);
            // Ações, permissões e programa padrão
            ui.vertical(|ui| {
                let paths = self.action_paths(entry);
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [120.0, 36.0],
                            egui::Button::new(
                                RichText::new(if entry.is_dir { "Abrir pasta" } else { "Abrir" })
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(c_primary()),
                        )
                        .clicked()
                    {
                        *action = Some(Action::Open(entry.clone()));
                    }
                    if ui.button("Copiar").clicked() {
                        *action = Some(Action::Copy(paths.clone()));
                    }
                    if ui.button("Recortar").clicked() {
                        *action = Some(Action::Cut(paths.clone()));
                    }
                    if ui.button("Renomear").clicked() {
                        *action = Some(Action::Rename(entry.path.clone()));
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Copiar caminho").clicked() {
                        *action = Some(Action::CopyPath(paths.clone()));
                    }
                    if ui.button("Lixeira").clicked() {
                        *action = Some(Action::Delete(paths.clone()));
                    }
                });
                if let Some(mode) = mode {
                    ui.add_space(8.0);
                    ui.label(RichText::new("PERMISSÕES").small().strong().color(c_faint()));
                    let mut new_mode = mode & 0o777;
                    ui.horizontal(|ui| {
                        for (label, shift) in [("Dono", 6), ("Grupo", 3), ("Outros", 0)] {
                            ui.vertical(|ui| {
                                ui.label(label);
                                for (bit, name) in
                                    [(4u32, "ler"), (2, "escrever"), (1, "executar")]
                                {
                                    let mut on = new_mode & (bit << shift) != 0;
                                    if ui.checkbox(&mut on, name).changed() {
                                        if on {
                                            new_mode |= bit << shift;
                                        } else {
                                            new_mode &= !(bit << shift);
                                        }
                                    }
                                }
                            });
                            ui.add_space(14.0);
                        }
                    });
                    if new_mode != mode & 0o777 {
                        match set_permissions(&entry.path, new_mode) {
                            Ok(()) => {
                                self.meta_cache = None;
                                self.status = format!("Permissões: {new_mode:o}");
                            }
                            Err(e) => {
                                self.error =
                                    Some(format!("Não foi possível mudar permissões: {e}"));
                            }
                        }
                    }
                }
                if !entry.is_dir {
                    let apps = self.apps_for(entry);
                    if !apps.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("ABRIR SEMPRE COM")
                                    .small()
                                    .strong()
                                    .color(c_faint()),
                            );
                            for app in &apps {
                                if ui.button(&app.name).clicked() {
                                    self.set_default_app(entry, app);
                                }
                            }
                        });
                    }
                }
            });
        });
    }


fn render_svg_icon(
    ctx: &egui::Context,
    icon_name: &str,
    path: &Path,
) -> Option<egui::TextureHandle> {
    let data = fs::read(path).ok()?;
    let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = 64.0 / size.width().max(size.height()).max(1.0);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(64, 64)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia usa alfa pré-multiplicado; egui espera sem pré-multiplicar.
    let mut rgba = pixmap.data().to_vec();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255) / a).min(255) as u8;
            }
        }
    }
    let color = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
    Some(ctx.load_texture(
        format!("app-icon-{icon_name}"),
        color,
        egui::TextureOptions::LINEAR,
    ))
}

    fn app_icon_texture(
        &mut self,
        ctx: &egui::Context,
        app: &fs_ops::DesktopApp,
    ) -> Option<egui::TextureId> {
        if !self.app_icons.contains_key(&app.icon) {
            let texture = fs_ops::find_app_icon(&app.icon).and_then(|path| {
                if path.extension().is_some_and(|e| e == "svg") {
                    return Self::render_svg_icon(ctx, &app.icon, &path);
                }
                let img = image::open(&path).ok()?.to_rgba8();
                let (w, h) = img.dimensions();
                if w == 0 || h == 0 || w > 512 || h > 512 {
                    return None;
                }
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    img.as_raw(),
                );
                Some(ctx.load_texture(
                    format!("app-icon-{}", app.icon),
                    color,
                    egui::TextureOptions::LINEAR,
                ))
            });
            self.app_icons.insert(app.icon.clone(), texture);
        }
        self.app_icons
            .get(&app.icon)
            .and_then(|t| t.as_ref().map(|t| t.id()))
    }

    fn app_row(&mut self, ui: &mut egui::Ui, app: &fs_ops::DesktopApp) -> bool {
        let texture = self.app_icon_texture(ui.ctx(), app);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 8.0, c_hover());
        }
        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.center().y - 12.0),
            Vec2::splat(24.0),
        );
        if let Some(tex) = texture {
            painter.image(
                tex,
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            // Reserva: quadrado colorido com a inicial do programa.
            let hash = app
                .name
                .bytes()
                .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
            let hue = (hash % 360) as f32 / 360.0;
            let color = egui::ecolor::Hsva::new(hue, 0.55, 0.75, 1.0);
            painter.rect_filled(icon_rect, 6.0, Color32::from(color));
            let initial = app
                .name
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            painter.text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                initial,
                FontId::proportional(14.0),
                Color32::WHITE,
            );
        }
        painter.text(
            Pos2::new(rect.left() + 42.0, rect.center().y),
            Align2::LEFT_CENTER,
            truncate(&app.name, 44),
            FontId::proportional(14.0),
            c_text(),
        );
        response.clicked()
    }

    fn open_with_dialog(&mut self, ctx: &egui::Context, path: &Path) {
        if self.all_apps_cache.is_none() {
            let dirs = self
                .applications_dirs
                .clone()
                .unwrap_or_else(fs_ops::applications_dirs);
            self.all_apps_cache = Some(fs_ops::all_apps(&dirs));
        }
        let entry = Entry {
            path: path.to_path_buf(),
            name_lower: String::new(),
            is_dir: false,
            is_symlink: false,
            size: 0,
            modified: None,
        };
        let recommended = self.apps_for(&entry);
        let all = self.all_apps_cache.clone().unwrap_or_default();
        let needle = self.open_with_search.trim().to_lowercase();
        let matches = |app: &fs_ops::DesktopApp| {
            needle.is_empty() || app.name.to_lowercase().contains(&needle)
        };
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        let mut chosen: Option<fs_ops::DesktopApp> = None;
        let mut custom = false;
        let mut cancelled = false;
        let mut search = self.open_with_search.clone();
        let mut cmd = self.open_with_cmd.clone();
        let focus_pending = self.dialog_focus_pending;

        egui::Window::new("Abrir com outro programa")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(440.0);
                ui.label(
                    RichText::new(format!("Escolha um programa para abrir {file_name}"))
                        .color(c_muted()),
                );
                ui.add_space(6.0);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut search)
                        .id(Id::new("open_with_search"))
                        .desired_width(440.0)
                        .margin(egui::Margin::symmetric(10, 8))
                        .hint_text("Buscar programa..."),
                );
                if focus_pending {
                    response.request_focus();
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .id_salt("open-with-apps")
                    .max_height(320.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let rec: Vec<_> =
                            recommended.iter().filter(|a| matches(a)).collect();
                        if !rec.is_empty() {
                            ui.label(
                                RichText::new("RECOMENDADOS")
                                    .small()
                                    .strong()
                                    .color(c_faint()),
                            );
                            for app in &rec {
                                if self.app_row(ui, app) {
                                    chosen = Some((*app).clone());
                                }
                            }
                            ui.add_space(6.0);
                        }
                        ui.label(
                            RichText::new("TODOS OS PROGRAMAS")
                                .small()
                                .strong()
                                .color(c_faint()),
                        );
                        let mut shown = 0;
                        for app in all.iter().filter(|a| matches(a)) {
                            if rec.iter().any(|r| r.name == app.name) {
                                continue;
                            }
                            if self.app_row(ui, app) {
                                chosen = Some(app.clone());
                            }
                            shown += 1;
                        }
                        if shown == 0 && rec.is_empty() {
                            ui.label(
                                RichText::new("Nenhum programa encontrado.")
                                    .color(c_muted()),
                            );
                        }
                    });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(
                    RichText::new("COMANDO PERSONALIZADO")
                        .small()
                        .strong()
                        .color(c_faint()),
                );
                ui.horizontal(|ui| {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut cmd)
                            .id(Id::new("open_with_cmd"))
                            .desired_width(330.0)
                            .margin(egui::Margin::symmetric(10, 8))
                            .hint_text("ex.: gimp, code, mpv"),
                    );
                    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        custom = true;
                    }
                    if ui
                        .add_enabled(!cmd.trim().is_empty(), egui::Button::new("Abrir"))
                        .clicked()
                    {
                        custom = true;
                    }
                });
                ui.add_space(8.0);
                if ui.button("Cancelar").clicked() {
                    cancelled = true;
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancelled = true;
                }
            });

        self.open_with_search = search;
        self.open_with_cmd = cmd;
        self.dialog_focus_pending = false;
        if let Some(app) = chosen {
            self.dialog = Dialog::None;
            self.open_with(path, &app.exec, &app.name);
        } else if custom {
            let name = self.open_with_cmd.trim().to_owned();
            if !name.is_empty() {
                self.dialog = Dialog::None;
                self.open_with(path, &name, &name);
            }
        } else if cancelled {
            self.dialog = Dialog::None;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(error) = self.error.clone() {
            let mut close = false;
            egui::Window::new("Ops")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.label(&error);
                    ui.add_space(8.0);
                    if ui.button("Fechar").clicked() {
                        close = true;
                    }
                });
            if close {
                self.error = None;
            }
            return;
        }

        if let Dialog::OpenWith(path) = self.dialog.clone() {
            self.open_with_dialog(ctx, &path);
            return;
        }

        let (title, confirm_label) = match &self.dialog {
            Dialog::None => return,
            Dialog::NewFolder => ("Nova pasta", "Criar"),
            Dialog::NewFile => ("Novo arquivo", "Criar"),
            Dialog::Rename(_) => ("Renomear", "Renomear"),
            Dialog::Delete(_) => ("Mover para a lixeira", "Mover para a lixeira"),
            Dialog::OpenWith(_) => ("Abrir com outro programa", "Abrir"),
        };

        let mut confirmed = false;
        let mut cancelled = false;
        let mut input = self.dialog_input.clone();
        let focus_pending = self.dialog_focus_pending;
        let delete_name = match &self.dialog {
            Dialog::Delete(paths) if paths.len() == 1 => paths[0]
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Dialog::Delete(paths) => format!("{} itens", paths.len()),
            _ => String::new(),
        };
        let is_delete = matches!(self.dialog, Dialog::Delete(_));

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                if is_delete {
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        confirmed = true;
                    }
                    ui.label(format!(
                        "Mover \"{delete_name}\" para a lixeira? Você pode desfazer logo depois."
                    ));
                } else {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut input)
                            .id(Id::new("dialog_input"))
                            .desired_width(340.0),
                    );
                    if focus_pending {
                        response.request_focus();
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        confirmed = true;
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(confirm_label).clicked() {
                        confirmed = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancelled = true;
                    }
                });
            });

        self.dialog_input = input;
        self.dialog_focus_pending = false;
        if cancelled {
            self.dialog = Dialog::None;
        } else if confirmed {
            self.confirm_dialog();
        }
    }
}

impl eframe::App for Explora {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_ui(ctx);
    }
}

impl Explora {
    fn update_ui(&mut self, ctx: &egui::Context) {
        if let Ok(mut holder) = self.egui_ctx.lock() {
            if holder.is_none() {
                *holder = Some(ctx.clone());
            }
        }
        if !self.theme_applied {
            self.theme_applied = true;
            apply_theme(ctx, self.light_theme);
        }
        self.poll_load();
        self.poll_job();
        self.thumbs.poll(ctx);
        if let Some(rx) = &self.open_rx {
            if let Ok(message) = rx.try_recv() {
                self.error = Some(message);
                self.open_rx = None;
            }
        }
        self.poll_watch();
        if self.loading || self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        // Arquivos soltos de outros aplicativos: copia para a pasta atual.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            let dest = self.current.clone();
            self.transfer(&dropped, &dest, false);
        }
        self.drop_targets.clear();
        self.item_rects.clear();
        self.poll_archive();
        self.poll_search();
        let mut action: Option<Action> = None;
        let visible = self.visible_entries();
        self.keyboard(ctx, &mut action, &visible);

        egui::TopBottomPanel::top("abas")
            .frame(
                egui::Frame::new()
                    .fill(c_panel())
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                self.tab_bar(ui);
            });

        egui::TopBottomPanel::top("barra")
            .frame(
                egui::Frame::new()
                    .fill(c_panel())
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                self.toolbar(ui, &mut action);
            });

        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(c_panel())
                    .inner_margin(egui::Margin::symmetric(10, 5)),
            )
            .show(ctx, |ui| {
                let visible_count = visible.len();
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!(
                        "{visible_count} de {} itens",
                        self.entries.len()
                    ));
                    if self.selected.len() == 1 {
                        if let Some(sel) = self.primary_selected() {
                            ui.weak(format!(
                                "· selecionado: {}",
                                sel.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            ));
                        }
                    } else if self.selected.len() > 1 {
                        let total: u64 = self
                            .entries
                            .iter()
                            .filter(|e| self.selected.contains(&e.path))
                            .map(|e| e.size)
                            .sum();
                        ui.weak(format!(
                            "· {} selecionados ({})",
                            self.selected.len(),
                            fs_ops::human_size(total)
                        ));
                    }
                    if let Some((paths, cut)) = &self.clipboard {
                        let what = if paths.len() == 1 {
                            paths[0]
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        } else {
                            format!("{} itens", paths.len())
                        };
                        ui.weak(format!(
                            "· {}: {}",
                            if *cut { "recortado" } else { "copiado" },
                            what
                        ));
                    }
                    if !self.status.is_empty() {
                        ui.weak(format!("· {}", self.status));
                    }
                    if self.loading {
                        ui.spinner();
                        ui.weak("carregando...");
                    }
                    if !self.undo_stack.is_empty() && ui.button("Desfazer").clicked() {
                        action = Some(Action::UndoTrash);
                    }
                    if let Some(job) = &self.job {
                        let total = job.total.lock().map(|t| *t).unwrap_or(0);
                        let done = job.done.lock().map(|d| *d).unwrap_or(0);
                        let fraction = if total > 0 {
                            (done as f32 / total as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ui.label(&job.label);
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_width(180.0)
                                .text(format!(
                                    "{} de {}",
                                    fs_ops::human_size(done),
                                    fs_ops::human_size(total)
                                )),
                        );
                        if ui.button("Cancelar").clicked() {
                            job.cancelled.store(true, AtomicOrdering::Relaxed);
                        }
                    }
                });
            });

        let collapsed = false;
        egui::SidePanel::left("locais")
            .resizable(!collapsed)
            .default_width(228.0)
            .min_width(64.0)
            .frame(
                egui::Frame::new()
                    .fill(c_panel())
                    .inner_margin(egui::Margin::symmetric(12, 12)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.sidebar(ui, &mut action);
                    });
            });

        if self.dual_pane {
            egui::SidePanel::right("painel-duplo")
                .resizable(true)
                .default_width(340.0)
                .min_width(240.0)
                .frame(
                    egui::Frame::new()
                        .fill(c_panel())
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ctx, |ui| {
                    self.pane2_ui(ui, &mut action);
                });
        } else if let Some(entry) = self.selected_entry() {
            egui::TopBottomPanel::bottom("detalhes")
                .resizable(true)
                .default_height(196.0)
                .min_height(150.0)
                .frame(
                    egui::Frame::new()
                        .fill(c_panel())
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.details(ui, &entry, &mut action);
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(c_bg())
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                if visible.is_empty() {
                    let message = if self.loading {
                        "Carregando...".to_owned()
                    } else if !self.search.trim().is_empty() {
                        format!("Nada encontrado para \"{}\" nesta pasta.", self.search.trim())
                    } else if !self.show_hidden
                        && self.entries.iter().any(|e| e.name().starts_with('.'))
                    {
                        "Só há itens ocultos aqui. Ative \"Ocultos\" para vê-los.".to_owned()
                    } else {
                        "Esta pasta está vazia.".to_owned()
                    };
                    ui.vertical_centered(|ui| {
                        ui.add_space(70.0);
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                        let ghost = Entry::folder(self.current.clone());
                        icon::draw_in(ui.painter(), rect, &ghost);
                        ui.add_space(8.0);
                        ui.label(RichText::new(message).size(15.0));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            // centraliza os botões aproximadamente
                            ui.add_space((ui.available_width() / 2.0 - 110.0).max(0.0));
                            if ui.button("Nova pasta").clicked() {
                                action = Some(Action::NewFolder);
                            }
                            if ui.button("Novo arquivo").clicked() {
                                action = Some(Action::NewFile);
                            }
                        });
                    });
                } else {
                    // Fundo registrado ANTES dos itens: quem fica por cima
                    // no egui é quem foi registrado por último, então os
                    // itens recebem o clique e o fundo só pega o vazio.
                    let area = ui.max_rect();
                    let background =
                        ui.interact(area, Id::new("fundo"), Sense::click_and_drag());
                    match self.view {
                        ViewMode::List => self.list_view(ui, &visible, &mut action),
                        ViewMode::Grid => self.grid_view(ui, &visible, &mut action),
                    }
                    if background.clicked() {
                        self.clear_selection();
                    }
                    background.context_menu(|ui| {
                        self.background_context_menu(ui, &mut action);
                    });
                }
            });

        // Caixa de selecao: arrastar comecando no vazio da area central.
        // (O fundo nao recebe o arrastar porque a area de rolagem captura.)
        {
            let (pressed, down, released, pos, ctrl) = ctx.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                    i.pointer.interact_pos(),
                    i.modifiers.ctrl,
                )
            });
            if pressed && self.dialog == Dialog::None && !self.dragging {
                if let Some(pos) = pos {
                    let over_item = self.item_rects.iter().any(|(r, _)| r.contains(pos));
                    let in_central = pos.x > 240.0 && pos.y > 108.0 && pos.y < 720.0;
                    if in_central && !over_item {
                        self.band_start = Some(pos);
                        self.band_base = if ctrl {
                            self.selected.clone()
                        } else {
                            HashSet::new()
                        };
                    }
                }
            }
            if down {
                if let (Some(start), Some(pos)) = (self.band_start, pos) {
                    if start.distance(pos) > 4.0 {
                        let band = Rect::from_two_pos(start, pos);
                        let mut selected = self.band_base.clone();
                        for (rect, path) in &self.item_rects {
                            if band.intersects(*rect) {
                                selected.insert(path.clone());
                            }
                        }
                        self.selected = selected;
                        let painter = ctx.layer_painter(egui::LayerId::new(
                            egui::Order::Foreground,
                            Id::new("caixa-selecao"),
                        ));
                        painter.rect_filled(
                            band,
                            4.0,
                            Color32::from_rgba_unmultiplied(77, 163, 255, 40),
                        );
                        painter.rect_stroke(
                            band,
                            4.0,
                            egui::Stroke::new(1.0_f32, c_accent()),
                            egui::StrokeKind::Inside,
                        );
                        ctx.request_repaint();
                    }
                }
            }
            if released {
                self.band_start = None;
                self.band_base.clear();
            }
        }

        // Fantasma do arrastar + destaque da pasta alvo.
        if self.dragging && !self.drag_paths.is_empty() {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    Id::new("arrastar"),
                ));
                if let Some((rect, _)) = self.drop_targets.iter().rev().find(|(rect, path)| {
                    rect.contains(pos)
                        && *path != self.current
                        && !self.drag_paths.contains(path)
                }) {
                    painter.rect_stroke(
                        *rect,
                        9.0,
                        egui::Stroke::new(2.0_f32, c_accent()),
                        egui::StrokeKind::Inside,
                    );
                }
                let label = if self.drag_paths.len() == 1 {
                    self.drag_paths[0]
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                } else {
                    format!("{} itens", self.drag_paths.len())
                };
                let ghost = Rect::from_min_size(
                    pos + Vec2::new(14.0, 14.0),
                    Vec2::new(170.0, 30.0),
                );
                painter.rect_filled(ghost, 8.0, c_selected_bg());
                painter.rect_stroke(
                    ghost,
                    8.0,
                    egui::Stroke::new(1.0_f32, c_accent()),
                    egui::StrokeKind::Inside,
                );
                painter.with_clip_rect(ghost).text(
                    ghost.left_center() + Vec2::new(10.0, 0.0),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
                ctx.request_repaint();
            }
        }

        self.dialogs(ctx);

        if let Some(action) = action {
            self.apply(ctx, action);
        }

        // Persiste preferências quando mudam
        let current_settings = (self.view, self.show_hidden, self.sort_by, self.ascending, self.light_theme, self.sidebar_collapsed);
        if current_settings != self.saved_settings {
            save_settings(&self.config_dir, current_settings);
            self.saved_settings = current_settings;
        }
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("O nome não pode ficar vazio.".to_owned());
    }
    if name.contains('/') || name.contains('\0') {
        return Err("O nome não pode conter \"/\".".to_owned());
    }
    if name == "." || name == ".." {
        return Err("Esse nome é reservado.".to_owned());
    }
    Ok(())
}

fn permission_string(mode: u32) -> String {
    let mut out = String::new();
    for (bit, ch) in [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ] {
        out.push(if mode & bit != 0 { ch } else { '-' });
    }
    out
}

fn is_text_extension(extension: &str) -> bool {
    [
        "txt", "md", "rs", "py", "js", "ts", "c", "h", "cpp", "java", "go", "sh", "html",
        "css", "json", "toml", "yaml", "yml", "ini", "cfg", "conf", "log", "csv", "xml",
        "desktop", "",
    ]
    .iter()
    .any(|e| extension.eq_ignore_ascii_case(e))
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| fs_ops::home_dir().join(".config"))
        .join("explora")
}

fn load_settings(dir: &Path) -> (ViewMode, bool, SortBy, bool, bool, bool) {
    let mut view = ViewMode::List;
    let mut hidden = false;
    let mut sort = SortBy::Name;
    let mut ascending = true;
    let mut light = false;
    let mut collapsed = false;
    if let Ok(content) = fs::read_to_string(dir.join("config.txt")) {
        for line in content.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("visao", "grade") => view = ViewMode::Grid,
                ("ocultos", "sim") => hidden = true,
                ("ordenar", v) => sort = SortBy::from_str(v),
                ("direcao", "decrescente") => ascending = false,
                ("tema", "claro") => light = true,
                ("barra", "recolhida") => collapsed = true,
                _ => {}
            }
        }
    }
    (view, hidden, sort, ascending, light, collapsed)
}

fn save_settings(dir: &Path, settings: (ViewMode, bool, SortBy, bool, bool, bool)) {
    let dir = dir.to_path_buf();
    if fs::create_dir_all(&dir).is_ok() {
        let content = format!(
            "visao={}\nocultos={}\nordenar={}\ndirecao={}\ntema={}\nbarra={}\n",
            if settings.0 == ViewMode::Grid { "grade" } else { "lista" },
            if settings.1 { "sim" } else { "nao" },
            settings.2.as_str(),
            if settings.3 { "crescente" } else { "decrescente" },
            if settings.4 { "claro" } else { "escuro" },
            if settings.5 { "recolhida" } else { "expandida" },
        );
        let _ = fs::write(dir.join("config.txt"), content);
    }
}

fn load_recents() -> Vec<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| fs_ops::home_dir().join(".local/share"));
    let Ok(content) = fs::read_to_string(data_home.join("recently-used.xbel")) else {
        return Vec::new();
    };
    let mut recents = Vec::new();
    for part in content.split("href=\"file://").skip(1) {
        if let Some(end) = part.find('"') {
            let raw = &part[..end];
            let decoded = percent_decode(raw);
            let path = PathBuf::from(decoded);
            if path.exists() && !recents.contains(&path) {
                recents.push(path);
            }
        }
        if recents.len() >= 8 {
            break;
        }
    }
    recents
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn load_favorites(dir: &Path) -> Vec<PathBuf> {
    fs::read_to_string(dir.join("favoritos.txt"))
        .map(|content| {
            content
                .lines()
                .map(|l| PathBuf::from(l.trim()))
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

fn save_favorites(dir: &Path, favorites: &[PathBuf]) {
    let dir = dir.to_path_buf();
    if fs::create_dir_all(&dir).is_ok() {
        let content = favorites
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let _ = fs::write(dir.join("favoritos.txt"), content);
    }
}


/// Locais da barra lateral. Chamado só ao trocar de pasta (resultado
/// cacheado), não a cada quadro como antes.
fn compute_places() -> Vec<(String, PathBuf)> {
    let home = fs_ops::home_dir();
    let mut places = vec![("Pasta pessoal".to_owned(), home.clone())];
    // Primeiro o padrao freedesktop (funciona em qualquer distro,
    // ambiente e idioma); nomes conhecidos como reserva.
    let config_home = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let xdg = fs_ops::xdg_user_dirs(&home, config_home.as_deref());
    let known: [(&str, &str, &[&str]); 6] = [
        ("Área de trabalho", "XDG_DESKTOP_DIR", &["Área de trabalho", "Desktop"]),
        ("Documentos", "XDG_DOCUMENTS_DIR", &["Documentos", "Documents"]),
        ("Downloads", "XDG_DOWNLOAD_DIR", &["Downloads"]),
        ("Imagens", "XDG_PICTURES_DIR", &["Imagens", "Pictures"]),
        ("Músicas", "XDG_MUSIC_DIR", &["Músicas", "Musicas", "Music"]),
        ("Vídeos", "XDG_VIDEOS_DIR", &["Vídeos", "Videos"]),
    ];
    for (label, key, candidates) in known {
        let path = xdg
            .get(key)
            .filter(|p| p.is_dir())
            .cloned()
            .or_else(|| fs_ops::user_folder(&home, candidates));
        if let Some(path) = path {
            places.push((label.to_owned(), path));
        }
    }
    places.push(("Raiz (/)".to_owned(), PathBuf::from("/")));
    places
}

/// Observa a pasta atual com inotify e avisa quando algo muda nela,
/// para a lista se atualizar sozinha (como Dolphin/Nautilus/Thunar)
/// sem polling e sem precisar apertar F5.
fn set_permissions(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let mut out: String = text.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

fn spawn_watcher(
    target: Arc<Mutex<PathBuf>>,
    ctx_holder: Arc<Mutex<Option<egui::Context>>>,
) -> Receiver<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return;
        }
        let mut watched: Option<PathBuf> = None;
        let mut wd: i32 = -1;
        let mut buffer = [0u8; 4096];
        loop {
            let current_target = target
                .lock()
                .map(|t| t.clone())
                .unwrap_or_else(|_| PathBuf::from("/"));
            if watched.as_ref() != Some(&current_target) {
                if wd >= 0 {
                    unsafe { libc::inotify_rm_watch(fd, wd) };
                    wd = -1;
                }
                if let Ok(c_path) = CString::new(current_target.as_os_str().as_bytes()) {
                    wd = unsafe {
                        libc::inotify_add_watch(
                            fd,
                            c_path.as_ptr(),
                            libc::IN_CREATE
                                | libc::IN_DELETE
                                | libc::IN_MODIFY
                                | libc::IN_MOVED_FROM
                                | libc::IN_MOVED_TO
                                | libc::IN_ATTRIB
                                | libc::IN_DELETE_SELF
                                | libc::IN_MOVE_SELF,
                        )
                    };
                }
                watched = Some(current_target);
            }
            let read = unsafe {
                libc::read(
                    fd,
                    buffer.as_mut_ptr() as *mut libc::c_void,
                    buffer.len(),
                )
            };
            if read > 0 {
                if tx.send(()).is_err() {
                    break;
                }
                if let Ok(holder) = ctx_holder.lock() {
                    if let Some(ctx) = holder.as_ref() {
                        ctx.request_repaint();
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        unsafe { libc::close(fd) };
    });
    rx
}

#[derive(Clone, Copy)]
enum NavIcon {
    Back,
    Forward,
    Up,
    Refresh,
}

/// Botão quadrado arredondado com ícone desenhado por formas.
fn nav_button(ui: &mut egui::Ui, icon: NavIcon, enabled: bool, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    let painter = ui.painter().clone();
    let bg = if !enabled {
        c_surface()
    } else if response.hovered() {
        c_hover()
    } else {
        c_surface()
    };
    painter.rect_filled(rect, 9.0, bg);
    painter.rect_stroke(
        rect,
        9.0,
        egui::Stroke::new(1.0_f32, c_border()),
        egui::StrokeKind::Inside,
    );
    let color = if enabled { c_text() } else { c_faint() };
    let stroke = egui::Stroke::new(2.0_f32, color);
    let c = rect.center();
    match icon {
        NavIcon::Back => {
            painter.line_segment([Pos2::new(c.x + 4.0, c.y - 7.0), Pos2::new(c.x - 4.0, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y + 7.0)], stroke);
        }
        NavIcon::Forward => {
            painter.line_segment([Pos2::new(c.x - 4.0, c.y - 7.0), Pos2::new(c.x + 4.0, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x + 4.0, c.y), Pos2::new(c.x - 4.0, c.y + 7.0)], stroke);
        }
        NavIcon::Up => {
            painter.line_segment([Pos2::new(c.x - 7.0, c.y + 4.0), Pos2::new(c.x, c.y - 4.0)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - 4.0), Pos2::new(c.x + 7.0, c.y + 4.0)], stroke);
        }
        NavIcon::Refresh => {
            // duas setas opostas em arco (desenho classico de atualizar,
            // grade 24x24 escalada para a caixa do botao)
            let scale = 20.0 / 24.0;
            let pt = |x: f32, y: f32| Pos2::new(c.x + (x - 12.0) * scale, c.y + (y - 12.0) * scale);
            let arc = |from_deg: f32, to_deg: f32| -> Vec<Pos2> {
                (0..=28)
                    .map(|i| {
                        let a = (from_deg + (to_deg - from_deg) * i as f32 / 28.0).to_radians();
                        pt(12.0 + 9.0 * a.cos(), 12.0 + 9.0 * a.sin())
                    })
                    .collect()
            };
            painter.add(egui::Shape::line(arc(195.0, 318.0), stroke));
            painter.add(egui::Shape::line(arc(15.0, 138.0), stroke));
            // ponta superior direita
            painter.line_segment([pt(23.0, 4.0), pt(23.0, 10.0)], stroke);
            painter.line_segment([pt(23.0, 10.0), pt(17.0, 10.0)], stroke);
            // ponta inferior esquerda
            painter.line_segment([pt(1.0, 20.0), pt(1.0, 14.0)], stroke);
            painter.line_segment([pt(1.0, 14.0), pt(7.0, 14.0)], stroke);
        }
    }
    let response = response.on_hover_text(tooltip);
    if enabled {
        response
    } else {
        // Desabilitado: não reporta clique
        ui.interact(rect, Id::new(("nav-off", tooltip)), Sense::hover())
            .on_hover_text(tooltip)
    }
}

/// Linha de lugar na barra lateral: largura total, destaque arredondado.
fn place_row(ui: &mut egui::Ui, label: &str, path: &Path, is_current: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let painter = ui.painter().clone();
    if is_current {
        painter.rect_filled(rect, 9.0, c_selected_bg());
        let bar = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + 7.0),
            Pos2::new(rect.left() + 3.0, rect.bottom() - 7.0),
        );
        painter.rect_filled(bar, 2.0, c_accent());
    } else if response.hovered() {
        painter.rect_filled(rect, 9.0, c_hover());
    }
    let entry = Entry::folder(path.to_path_buf());
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 11.0),
        Vec2::splat(22.0),
    );
    icon::draw_in(&painter, icon_rect, &entry);
    painter.text(
        Pos2::new(rect.left() + 42.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        c_text(),
    );
    response
}

#[cfg(test)]
mod interaction_tests {
    use super::*;

    fn frame(app: &mut Explora, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.update_ui(ctx));
    }

    fn wait_loaded(app: &mut Explora, ctx: &egui::Context, time: &mut f64) {
        // Runner ARM do CI e lento: espera generosa para nao falhar a toa.
        for _ in 0..1200 {
            *time += 0.016;
            frame(app, ctx, *time, vec![]);
            if !app.loading && app.entries_version > 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("pasta não carregou: loading={} entries={}", app.loading, app.entries.len());
    }

    fn click(app: &mut Explora, ctx: &egui::Context, time: &mut f64, pos: Pos2, button: egui::PointerButton) {
        *time += 0.05;
        frame(app, ctx, *time, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            *time += 0.05;
            frame(
                app,
                ctx,
                *time,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
            );
        }
    }

    #[test]
    fn clicar_em_pastas_e_arquivos_funciona() {
        let base = std::env::temp_dir().join(format!(
            "explora-interacao-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let pasta = base.join("pasta-a");
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("dentro.txt"), "oi").unwrap();
        fs::write(base.join("arquivo.txt"), "ola").unwrap();

        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        app.view = ViewMode::List;
        app.search.clear();
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.entries.len(), 2);

        // Clique simples na primeira linha (pasta-a) seleciona
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        assert_eq!(
            app.primary_selected().map(|p| p.as_path()),
            Some(pasta.as_path()),
            "clique na pasta deveria selecionar"
        );

        // Clique duplo entra na pasta
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, pasta, "clique duplo deveria entrar na pasta");
        assert_eq!(app.entries.len(), 1);

        // Botão Voltar (canto superior esquerdo) volta
        click(&mut app, &ctx, &mut time, Pos2::new(30.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, base);

        // Clique no arquivo (segunda linha) seleciona
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        assert_eq!(
            app.primary_selected().map(|p| p.as_path()),
            Some(base.join("arquivo.txt").as_path()),
            "clique no arquivo deveria selecionar"
        );

        // Botão direito no arquivo abre o menu; clicar em Copiar funciona
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 323.0), egui::PointerButton::Primary);
        assert!(app.clipboard.is_some(), "menu de contexto > Copiar deveria funcionar");

        // Clique no vazio desseleciona
        click(&mut app, &ctx, &mut time, Pos2::new(500.0, 500.0), egui::PointerButton::Primary);
        assert!(app.selected.is_empty(), "clique no vazio deveria desselecionar");

        // Grade: clique no primeiro cartão seleciona a pasta
        app.view = ViewMode::Grid;
        time += 0.016;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(315.0, 228.0), egui::PointerButton::Primary);
        assert_eq!(
            app.primary_selected().map(|p| p.as_path()),
            Some(pasta.as_path()),
            "clique no cartão da grade deveria selecionar"
        );

        // Roda do mouse rola a lista
        app.view = ViewMode::List;
        for i in 0..100 {
            fs::write(base.join(format!("rolagem-{i:03}.txt")), "x").unwrap();
        }
        app.reload();
        wait_loaded(&mut app, &ctx, &mut time);
        let offset_antes = app.list_offset;
        time += 0.05;
        frame(
            &mut app,
            &ctx,
            time,
            vec![
                egui::Event::PointerMoved(Pos2::new(500.0, 338.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(0.0, -5.0),
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        for _ in 0..5 {
            time += 0.05;
            frame(&mut app, &ctx, time, vec![]);
        }
        assert!(
            app.list_offset > offset_antes,
            "roda do mouse deveria rolar a lista (offset {})",
            app.list_offset
        );

        let _ = fs::remove_dir_all(&base);
    }
    fn key(app: &mut Explora, ctx: &egui::Context, time: &mut f64, key: egui::Key, ctrl: bool) {
        *time += 0.05;
        let modifiers = egui::Modifiers {
            ctrl,
            command: ctrl,
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(*time),
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.update_ui(ctx));
    }

    #[test]
    fn botoes_busca_e_dialogo_funcionam() {
        let base = std::env::temp_dir().join(format!(
            "explora-botoes-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join("arquivo.txt"), "ola").unwrap();
        fs::write(base.join("outro.log"), "log").unwrap();

        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        app.view = ViewMode::List;
        app.search.clear();
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);

        // Busca: clica no campo, digita e filtra
        click(&mut app, &ctx, &mut time, Pos2::new(130.0, 120.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("arquivo".to_owned())]);
        assert_eq!(app.search, "arquivo", "digitar na busca deveria funcionar");
        assert_eq!(app.visible_entries().len(), 1, "busca deveria filtrar");
        app.search.clear();

        // Nova pasta: botão abre o diálogo, digitar + Enter cria
        click(&mut app, &ctx, &mut time, Pos2::new(790.0, 120.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::NewFolder), "diálogo deveria abrir");
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]); // foco no campo
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("pasta-criada".to_owned())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        assert!(
            base.join("pasta-criada").is_dir(),
            "Enter no diálogo deveria criar a pasta"
        );

        // Barra lateral: Pasta pessoal navega, Voltar retorna
        wait_loaded(&mut app, &ctx, &mut time);
        click(&mut app, &ctx, &mut time, Pos2::new(110.0, 243.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, fs_ops::home_dir(), "clique na lateral deveria navegar");
        click(&mut app, &ctx, &mut time, Pos2::new(30.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, base);

        let _ = fs::remove_dir_all(&base);
    }
    // ---------- bateria completa: todas as funções ----------
    fn temp_base(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "explora-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn make_app(base: &Path) -> (Explora, egui::Context, f64) {
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let cfg = base.join(".config-teste");
        let mut app = Explora::with_config_dir(Some(base.to_path_buf()), cfg);
        app.view = ViewMode::List;
        app.search.clear();
        app.show_hidden = false;
        app.places_cache = vec![("Pasta pessoal".to_owned(), base.to_path_buf())];
        app.mounts = Vec::new();
        app.trash_root = Some(base.join(".lixeira"));
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        (app, ctx, time)
    }

    fn wait_until(
        app: &mut Explora,
        ctx: &egui::Context,
        time: &mut f64,
        mut cond: impl FnMut(&Explora) -> bool,
        what: &str,
    ) {
        for _ in 0..1800 {
            if cond(app) {
                return;
            }
            *time += 0.016;
            frame(app, ctx, *time, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("tempo esgotado esperando: {what}");
    }

    fn script(base: &Path, name: &str, body: &str) -> String {
        let path = base.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path.display().to_string()
    }

    #[test]
    fn abrir_arquivo_de_todas_as_formas() {
        let base = temp_base("abrir");
        fs::write(base.join("documento.txt"), "conteudo").unwrap();
        let registro = base.join("zzz-abriu.txt");
        let abridor = script(
            &base,
            "zzz-abridor.sh",
            &format!(
                "echo \"$1|${{LD_LIBRARY_PATH:-vazio}}\" >> {}",
                registro.display()
            ),
        );
        let (mut app, ctx, mut time) = make_app(&base);
        app.opener_cmd = Some(abridor);
        // mesmo com o ambiente poluido (como o AppImage faz), o filho recebe limpo
        std::env::set_var("LD_LIBRARY_PATH", "/tmp/libs-do-appimage");

        // clique duplo no arquivo (primeira linha)
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |_| registro.exists(), "abridor chamado");
        std::env::remove_var("LD_LIBRARY_PATH");
        let conteudo = fs::read_to_string(&registro).unwrap();
        assert!(conteudo.contains("documento.txt"), "abriu o arquivo certo: {conteudo}");
        assert!(conteudo.contains("|vazio"), "ambiente do filho limpo: {conteudo}");
        assert!(app.error.is_none(), "sem erro ao abrir: {:?}", app.error);

        // Enter abre o selecionado
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| fs::read_to_string(&registro).map(|c| c.lines().count()).unwrap_or(0) >= 2,
            "Enter abriu",
        );

        // menu de contexto > Abrir (primeiro item)
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 228.0), egui::PointerButton::Primary);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| fs::read_to_string(&registro).map(|c| c.lines().count()).unwrap_or(0) >= 3,
            "menu Abrir abriu",
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn abridor_que_falha_mostra_erro() {
        let base = temp_base("abrir-erro");
        fs::write(base.join("documento.txt"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        app.opener_cmd = Some("/nao/existe-abridor".to_owned());
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |a| a.error.is_some(), "erro visível");
        assert!(app.error.as_ref().unwrap().contains("Não foi possível abrir"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn navegacao_completa() {
        let base = temp_base("navegar");
        let sub = base.join("subpasta");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("dentro.txt"), "x").unwrap();
        fs::write(base.join("raiz.txt"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);

        // entra na subpasta (primeira linha), Subir volta
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, sub);
        click(&mut app, &ctx, &mut time, Pos2::new(116.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, base, "Subir");
        // Voltar e Avançar
        click(&mut app, &ctx, &mut time, Pos2::new(28.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, sub, "Voltar");
        click(&mut app, &ctx, &mut time, Pos2::new(72.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, base, "Avançar");
        // Atualizar enxerga arquivo novo
        fs::write(base.join("novo.txt"), "x").unwrap();
        click(&mut app, &ctx, &mut time, Pos2::new(160.0, 68.0), egui::PointerButton::Primary);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |a| a.entries.iter().any(|e| e.name() == "novo.txt"),
            "Atualizar",
        );
        // Breadcrumb: Raiz
        click(&mut app, &ctx, &mut time, Pos2::new(218.0, 68.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |a| a.current == Path::new("/"), "breadcrumb Raiz");
        // Ctrl+L digita caminho e Enter navega
        key(&mut app, &ctx, &mut time, egui::Key::L, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text(sub.display().to_string())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(&mut app, &ctx, &mut time, |a| a.current == sub, "Ctrl+L navegou");
        // caminho inválido mostra erro e não navega
        key(&mut app, &ctx, &mut time, egui::Key::L, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("/nao/existe-xyz".to_owned())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        assert!(app.error.is_some(), "caminho inválido deveria dar erro");
        assert_eq!(app.current, sub);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn toolbar_visao_ordenacao_ocultos_busca() {
        let base = temp_base("toolbar");
        fs::write(base.join("b-grande.bin"), vec![0u8; 5000]).unwrap();
        fs::write(base.join("a-pequeno.txt"), "x").unwrap();
        fs::write(base.join(".oculto"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        assert_eq!(app.visible_entries().len(), 2, "oculto escondido");

        // Grade e Lista
        click(&mut app, &ctx, &mut time, Pos2::new(370.0, 120.0), egui::PointerButton::Primary);
        assert_eq!(app.view, ViewMode::Grid, "botão Grade");
        click(&mut app, &ctx, &mut time, Pos2::new(315.0, 120.0), egui::PointerButton::Primary);
        assert_eq!(app.view, ViewMode::List, "botão Lista");

        // Ocultos mostra o .oculto
        click(&mut app, &ctx, &mut time, Pos2::new(665.0, 120.0), egui::PointerButton::Primary);
        assert!(app.show_hidden, "checkbox Ocultos");
        assert_eq!(app.visible_entries().len(), 3);
        click(&mut app, &ctx, &mut time, Pos2::new(665.0, 120.0), egui::PointerButton::Primary);
        assert!(!app.show_hidden);

        // Direção inverte
        click(&mut app, &ctx, &mut time, Pos2::new(590.0, 120.0), egui::PointerButton::Primary);
        assert!(!app.ascending, "botão Decrescente");
        assert_eq!(app.visible_entries()[0].name(), "b-grande.bin");
        click(&mut app, &ctx, &mut time, Pos2::new(590.0, 120.0), egui::PointerButton::Primary);
        assert!(app.ascending);

        // Combo Ordenar > Tamanho
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 120.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 183.0), egui::PointerButton::Primary);
        assert_eq!(app.sort_by, SortBy::Size, "ordenar por tamanho");
        assert_eq!(app.visible_entries()[0].name(), "a-pequeno.txt");

        // Cabeçalho NOME ordena por nome
        click(&mut app, &ctx, &mut time, Pos2::new(300.0, 168.0), egui::PointerButton::Primary);
        assert_eq!(app.sort_by, SortBy::Name, "cabeçalho NOME");

        // Busca sem resultado e Limpar
        click(&mut app, &ctx, &mut time, Pos2::new(130.0, 120.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("zzz-nada".to_owned())]);
        assert_eq!(app.visible_entries().len(), 0, "busca sem resultado");
        click(&mut app, &ctx, &mut time, Pos2::new(305.0, 120.0), egui::PointerButton::Primary);
        assert!(app.search.is_empty(), "botão Limpar busca");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn criar_renomear_duplicar() {
        let base = temp_base("criar");
        fs::write(base.join("original.txt"), "dados").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);

        // Novo arquivo pelo botão
        click(&mut app, &ctx, &mut time, Pos2::new(890.0, 120.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::NewFile), "diálogo novo arquivo");
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("criado.txt".to_owned())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(&mut app, &ctx, &mut time, |_| base.join("criado.txt").exists(), "arquivo criado");

        // Renomear com F2 (seleciona original: linhas ordenadas criado, original)
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |a| a.entries.iter().any(|e| e.name() == "criado.txt"),
            "lista recarregou com o arquivo criado",
        );
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("original.txt").as_path()));
        key(&mut app, &ctx, &mut time, egui::Key::F2, false);
        assert!(matches!(app.dialog, Dialog::Rename(_)), "diálogo renomear");
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text("renomeado.txt".to_owned())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| base.join("renomeado.txt").exists() && !base.join("original.txt").exists(),
            "renomeado",
        );

        // Duplicar com Ctrl+D
        app.select_only(base.join("renomeado.txt"));
        key(&mut app, &ctx, &mut time, egui::Key::D, true);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| {
                fs::read_dir(&base)
                    .map(|d| d.count())
                    .unwrap_or(0)
                    >= 3
            },
            "duplicado",
        );
        let nomes: Vec<String> = fs::read_dir(&base)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect();
        assert!(
            nomes.iter().any(|n| n.contains("cópia")),
            "duplicata com nome de cópia: {nomes:?}"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn copiar_recortar_colar() {
        let base = temp_base("colar");
        let sub = base.join("destino");
        fs::create_dir_all(&sub).unwrap();
        fs::write(base.join("copiar.txt"), "c").unwrap();
        fs::write(base.join("mover.txt"), "m").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);

        // Ctrl+C em copiar.txt (linhas: destino, copiar, mover)
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("copiar.txt").as_path()));
        key(&mut app, &ctx, &mut time, egui::Key::C, true);
        assert!(app.clipboard.is_some(), "Ctrl+C");
        // entra em destino e cola com Ctrl+V
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        key(&mut app, &ctx, &mut time, egui::Key::V, true);
        wait_until(&mut app, &ctx, &mut time, |_| sub.join("copiar.txt").exists(), "colado");
        assert!(base.join("copiar.txt").exists(), "cópia mantém original");

        // volta, Ctrl+X em mover.txt, destino, botão Colar
        click(&mut app, &ctx, &mut time, Pos2::new(28.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 278.0), egui::PointerButton::Primary);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("mover.txt").as_path()));
        key(&mut app, &ctx, &mut time, egui::Key::X, true);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, sub, "entrou em destino para colar");
        click(&mut app, &ctx, &mut time, Pos2::new(975.0, 120.0), egui::PointerButton::Primary);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| sub.join("mover.txt").exists() && !base.join("mover.txt").exists(),
            "movido pelo botão Colar",
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn lixeira_e_desfazer() {
        let base = temp_base("lixeira");
        fs::write(base.join("apagar.txt"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        key(&mut app, &ctx, &mut time, egui::Key::Delete, false);
        assert!(matches!(app.dialog, Dialog::Delete(_)), "confirmação da lixeira");
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(&mut app, &ctx, &mut time, |_| !base.join("apagar.txt").exists(), "foi pra lixeira");
        let info = base.join(".lixeira/info/apagar.txt.trashinfo");
        assert!(info.exists(), "trashinfo criado");
        assert!(fs::read_to_string(&info).unwrap().contains("Path="));
        key(&mut app, &ctx, &mut time, egui::Key::Z, true);
        wait_until(&mut app, &ctx, &mut time, |_| base.join("apagar.txt").exists(), "Ctrl+Z restaurou");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn favoritos_e_terminal() {
        let base = temp_base("favoritos");
        let sub = base.join("querida");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("x.txt"), "x").unwrap();
        fs::write(base.join("y.txt"), "y").unwrap();
        let registro = base.join("terminal.txt");
        let terminal = script(&base, "terminal.sh", &format!("pwd > {}", registro.display()));
        let (mut app, ctx, mut time) = make_app(&base);
        app.terminal_cmd = Some(terminal);

        // entra na subpasta e favorita
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, sub);
        // botão + do trilho
        click(&mut app, &ctx, &mut time, Pos2::new(110.0, 383.0), egui::PointerButton::Primary);
        assert!(app.favorites.contains(&sub), "favoritou: {:?}", app.favorites);
        // volta pra base pelo Subir e clica no favorito
        click(&mut app, &ctx, &mut time, Pos2::new(116.0, 68.0), egui::PointerButton::Primary);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.current, base);
        click(&mut app, &ctx, &mut time, Pos2::new(110.0, 348.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |a| a.current == sub, "favorito navegou");

        // Terminal aqui abre na pasta atual
        click(&mut app, &ctx, &mut time, Pos2::new(1060.0, 120.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |_| registro.exists(), "terminal aberto");
        assert_eq!(fs::read_to_string(&registro).unwrap().trim(), sub.display().to_string());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn teclado_setas_e_atalhos() {
        let base = temp_base("teclado");
        fs::write(base.join("a.txt"), "x").unwrap();
        fs::write(base.join("b.txt"), "x").unwrap();
        fs::write(base.join(".oculto"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        key(&mut app, &ctx, &mut time, egui::Key::ArrowDown, false);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("a.txt").as_path()), "seta baixo 1");
        key(&mut app, &ctx, &mut time, egui::Key::ArrowDown, false);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("b.txt").as_path()), "seta baixo 2");
        key(&mut app, &ctx, &mut time, egui::Key::ArrowUp, false);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("a.txt").as_path()), "seta cima");
        key(&mut app, &ctx, &mut time, egui::Key::End, false);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("b.txt").as_path()), "End");
        key(&mut app, &ctx, &mut time, egui::Key::Home, false);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("a.txt").as_path()), "Home");
        key(&mut app, &ctx, &mut time, egui::Key::H, true);
        assert!(app.show_hidden, "Ctrl+H mostra ocultos");
        assert_eq!(app.visible_entries().len(), 3);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn pasta_vazia_e_menu_de_fundo() {
        let base = temp_base("vazia");
        let vazia = base.join("vazia");
        fs::create_dir_all(&vazia).unwrap();
        let (mut app, ctx, mut time) = make_app(&vazia);
        assert!(app.entries.is_empty());
        // botão Nova pasta do estado vazio
        click(&mut app, &ctx, &mut time, Pos2::new(600.0, 348.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::NewFolder), "nova pasta do estado vazio");
        key(&mut app, &ctx, &mut time, egui::Key::Escape, false);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        assert!(matches!(app.dialog, Dialog::None), "Escape fecha diálogo");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn icone_svg_renderiza() {
        let dir = temp_base("svg");
        let svg = dir.join("app.svg");
        fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="4" y="4" width="56" height="56" rx="12" fill="#e11d48"/></svg>"##).unwrap();
        let ctx = egui::Context::default();
        assert!(Explora::render_svg_icon(&ctx, "app", &svg).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferencias_persistem() {
        let base = temp_base("prefs");
        fs::write(base.join("x.txt"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        click(&mut app, &ctx, &mut time, Pos2::new(370.0, 120.0), egui::PointerButton::Primary);
        assert_eq!(app.view, ViewMode::Grid);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        let cfg = base.join(".config-teste");
        let content = fs::read_to_string(cfg.join("config.txt")).unwrap();
        assert!(content.contains("visao=grade"), "salvou preferência: {content}");
        // nova instância lê a preferência
        let app2 = Explora::with_config_dir(Some(base.clone()), cfg);
        assert_eq!(app2.view, ViewMode::Grid, "leu preferência salva");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn detalhes_botoes_e_copiar_caminho() {
        let base = temp_base("detalhes");
        fs::write(base.join("nota.txt"), "linha de previa").unwrap();
        let registro = base.join("zzz-abriu.txt");
        let abridor = script(&base, "zzz-abridor.sh", &format!("echo \"$1\" >> {}", registro.display()));
        let (mut app, ctx, mut time) = make_app(&base);
        app.opener_cmd = Some(abridor);
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 202.0), egui::PointerButton::Primary);
        assert_eq!(app.primary_selected().map(|p| p.as_path()), Some(base.join("nota.txt").as_path()));
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        // prévia de texto carregada no painel
        assert!(
            app.preview_cache
                .as_ref()
                .map(|(_, text)| text.contains("linha de previa"))
                .unwrap_or(false),
            "prévia do arquivo de texto"
        );
        // botão Copiar do painel
        click(&mut app, &ctx, &mut time, Pos2::new(952.0, 567.0), egui::PointerButton::Primary);
        assert!(app.clipboard.is_some(), "botão Copiar dos detalhes");
        // botão Copiar caminho
        click(&mut app, &ctx, &mut time, Pos2::new(847.0, 607.0), egui::PointerButton::Primary);
        assert_eq!(app.status, "Caminho copiado.", "botão Copiar caminho");
        // botão Abrir
        click(&mut app, &ctx, &mut time, Pos2::new(847.0, 567.0), egui::PointerButton::Primary);
        wait_until(&mut app, &ctx, &mut time, |_| registro.exists(), "botão Abrir abriu");
        // botão Renomear abre diálogo, Escape fecha
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(1100.0, 567.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::Rename(_)), "botão Renomear");
        key(&mut app, &ctx, &mut time, egui::Key::Escape, false);
        // botão Lixeira abre confirmação, Escape fecha sem apagar
        click(&mut app, &ctx, &mut time, Pos2::new(940.0, 607.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::Delete(_)), "botão Lixeira");
        key(&mut app, &ctx, &mut time, egui::Key::Escape, false);
        assert!(base.join("nota.txt").exists(), "Escape não apagou");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn menu_de_fundo_e_remover_favorito() {
        let base = temp_base("menu-fundo");
        let sub = base.join("querida");
        fs::create_dir_all(&sub).unwrap();
        fs::write(base.join("arquivo.txt"), "x").unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        app.favorites = vec![sub.clone()];

        // botão direito no vazio > Nova pasta
        click(&mut app, &ctx, &mut time, Pos2::new(500.0, 470.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(560.0, 495.0), egui::PointerButton::Primary);
        assert!(matches!(app.dialog, Dialog::NewFolder), "menu de fundo > Nova pasta");
        key(&mut app, &ctx, &mut time, egui::Key::Escape, false);

        // copiar arquivo, menu de fundo > Colar aqui (mesma pasta = cópia)
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        key(&mut app, &ctx, &mut time, egui::Key::C, true);
        click(&mut app, &ctx, &mut time, Pos2::new(500.0, 470.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(560.0, 545.0), egui::PointerButton::Primary);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| {
                fs::read_dir(&base)
                    .map(|d| {
                        d.filter_map(|e| e.ok())
                            .any(|e| e.file_name().to_string_lossy().contains("cópia"))
                    })
                    .unwrap_or(false)
            },
            "menu de fundo > Colar aqui",
        );

        // botão direito no favorito > Remover dos favoritos
        click(&mut app, &ctx, &mut time, Pos2::new(110.0, 348.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(190.0, 373.0), egui::PointerButton::Primary);
        assert!(app.favorites.is_empty(), "removeu favorito: {:?}", app.favorites);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn abrir_com_programa_da_lista_e_outro() {
        let base = temp_base("abrir-com");
        fs::write(base.join("nota.txt"), "oi").unwrap();
        let registro = base.join("zzz-registro.txt");
        let editor = script(
            &base,
            "zzz-editor.sh",
            &format!("echo \"editor:$1\" >> {}", registro.display()),
        );
        let apps_dir = base.join("applications");
        fs::create_dir_all(&apps_dir).unwrap();
        fs::write(
            apps_dir.join("editor-teste.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Editor de Teste\nExec={editor} %f\nMimeType=text/plain;\n"
            ),
        )
        .unwrap();
        fs::write(
            apps_dir.join("imagem.desktop"),
            "[Desktop Entry]\nType=Application\nName=So Imagem\nExec=foo %f\nMimeType=image/png;\n",
        )
        .unwrap();
        let (mut app, ctx, mut time) = make_app(&base);
        app.applications_dirs = Some(vec![apps_dir]);

        // botão direito > Abrir com... > Editor de Teste
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 278.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(700.0, 278.0), egui::PointerButton::Primary);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| {
                fs::read_to_string(&registro)
                    .map(|c| c.contains("editor:") && c.contains("nota.txt"))
                    .unwrap_or(false)
            },
            "abriu com o programa da lista",
        );

        // Outro programa... digitando o comando
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Secondary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        click(&mut app, &ctx, &mut time, Pos2::new(480.0, 278.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        // itens do submenu: Editor de Teste, separador, Outro programa...
        click(&mut app, &ctx, &mut time, Pos2::new(700.0, 313.0), egui::PointerButton::Primary);
        assert!(
            matches!(app.dialog, Dialog::OpenWith(_)),
            "diálogo outro programa"
        );
        time += 0.05;
        frame(&mut app, &ctx, time, vec![]);
        // clica no campo de comando personalizado (parte inferior do dialogo)
        click(&mut app, &ctx, &mut time, Pos2::new(520.0, 612.0), egui::PointerButton::Primary);
        time += 0.05;
        frame(&mut app, &ctx, time, vec![egui::Event::Text(editor.clone())]);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |_| {
                fs::read_to_string(&registro)
                    .map(|c| c.lines().count() >= 2)
                    .unwrap_or(false)
            },
            "abriu com outro programa digitado",
        );
        let _ = fs::remove_dir_all(&base);
    }

    fn frame_mod(
        app: &mut Explora,
        ctx: &egui::Context,
        time: &mut f64,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) {
        *time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1180.0, 760.0))),
            time: Some(*time),
            modifiers,
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.update_ui(ctx));
    }

    fn click_mod(
        app: &mut Explora,
        ctx: &egui::Context,
        time: &mut f64,
        pos: Pos2,
        modifiers: egui::Modifiers,
    ) {
        frame_mod(app, ctx, time, vec![egui::Event::PointerMoved(pos)], modifiers);
        for pressed in [true, false] {
            frame_mod(
                app,
                ctx,
                time,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers,
                    },
                ],
                modifiers,
            );
        }
    }

    fn drag(
        app: &mut Explora,
        ctx: &egui::Context,
        time: &mut f64,
        from: Pos2,
        to: Pos2,
    ) {
        let m = egui::Modifiers::default();
        frame_mod(app, ctx, time, vec![egui::Event::PointerMoved(from)], m);
        frame_mod(
            app,
            ctx,
            time,
            vec![
                egui::Event::PointerMoved(from),
                egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: m,
                },
            ],
            m,
        );
        for step in 1..=8 {
            let pos = from + (to - from) * (step as f32 / 8.0);
            frame_mod(app, ctx, time, vec![egui::Event::PointerMoved(pos)], m);
        }
        frame_mod(
            app,
            ctx,
            time,
            vec![
                egui::Event::PointerMoved(to),
                egui::Event::PointerButton {
                    pos: to,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: m,
                },
            ],
            m,
        );
    }

    #[test]
    fn selecao_multipla_e_arrastar() {
        let base = std::env::temp_dir().join(format!(
            "explora-multi-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("destino")).unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(base.join(name), "x").unwrap();
        }
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        app.view = ViewMode::List;
        app.sort_by = SortBy::Name;
        app.ascending = true;
        app.trash_root = Some(base.join("lixeira-teste"));
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.entries.len(), 4);
        // Linhas: destino=164, a=202, b=240, c=278
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        let shift = egui::Modifiers { shift: true, ..Default::default() };

        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        assert_eq!(app.selected.len(), 1, "clique simples");
        click_mod(&mut app, &ctx, &mut time, Pos2::new(420.0, 316.0), shift);
        assert_eq!(app.selected.len(), 3, "shift seleciona o intervalo");
        click_mod(&mut app, &ctx, &mut time, Pos2::new(420.0, 278.0), ctrl);
        assert_eq!(app.selected.len(), 2, "ctrl alterna");
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        assert_eq!(app.selected.len(), 4, "ctrl+a seleciona tudo");

        // Caixa de selecao no fundo: de (500,320) ate (300,190) pega a+b+c
        drag(&mut app, &ctx, &mut time, Pos2::new(500.0, 358.0), Pos2::new(300.0, 248.0));
        assert_eq!(app.selected.len(), 3, "caixa de selecao: {:?}", app.selected);

        // Arrastar a.txt para a pasta destino move o arquivo
        click(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), egui::PointerButton::Primary);
        drag(&mut app, &ctx, &mut time, Pos2::new(420.0, 240.0), Pos2::new(420.0, 202.0));
        wait_until(&mut app, &ctx, &mut time, |a| !a.loading, "recarregar apos arrastar");
        assert!(base.join("destino/a.txt").exists(), "arrastar moveu para destino");
        assert!(!base.join("a.txt").exists(), "origem sumiu apos mover");

        // Lixeira em lote + desfazer
        key(&mut app, &ctx, &mut time, egui::Key::A, true);
        key(&mut app, &ctx, &mut time, egui::Key::Delete, false);
        key(&mut app, &ctx, &mut time, egui::Key::Enter, false);
        wait_until(&mut app, &ctx, &mut time, |a| !a.loading, "recarregar apos lixeira");
        assert!(!base.join("b.txt").exists() && !base.join("c.txt").exists(), "lote na lixeira");
        key(&mut app, &ctx, &mut time, egui::Key::Z, true);
        wait_until(&mut app, &ctx, &mut time, |a| !a.loading, "recarregar apos desfazer");
        assert!(base.join("b.txt").exists() && base.join("c.txt").exists(), "desfazer restaurou o lote");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn miniaturas_de_imagens() {
        let base = std::env::temp_dir().join(format!(
            "explora-thumbs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        for (name, color) in [("foto1.png", [200u8, 60, 60, 255]), ("foto2.png", [60, 160, 90, 255])] {
            let img = image::RgbaImage::from_pixel(320, 240, image::Rgba(color));
            img.save(base.join(name)).unwrap();
        }
        fs::write(base.join("texto.txt"), "oi").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        app.view = ViewMode::Grid;
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |a| a.thumbs.ready_count() >= 2,
            "miniaturas decodificadas",
        );
        // Cache em disco criado
        let cache_dir = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| fs_ops::home_dir().join(".cache"))
            .join("explora/thumbs");
        assert!(cache_dir.is_dir(), "cache de miniaturas existe");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn abas_navegacao_e_arrastar() {
        let base = std::env::temp_dir().join(format!(
            "explora-abas-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("outra")).unwrap();
        fs::write(base.join("a.txt"), "a").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        app.view = ViewMode::List;
        app.sort_by = SortBy::Name;
        app.ascending = true;
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        frame(&mut app, &ctx, time, vec![]);
        assert_eq!(app.tabs.len(), 1, "comeca com uma aba");
        key(&mut app, &ctx, &mut time, egui::Key::T, true);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.tabs.len(), 2, "ctrl+t abre aba");
        assert_eq!(app.active_tab, 1);
        app.navigate(base.join("outra"));
        wait_loaded(&mut app, &ctx, &mut time);
        assert!(app.current.ends_with("outra"));
        key(&mut app, &ctx, &mut time, egui::Key::Tab, true);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.active_tab, 0, "ctrl+tab alterna");
        assert_eq!(app.current, base, "primeira aba intacta");
        frame(&mut app, &ctx, time, vec![]);
        drag(&mut app, &ctx, &mut time, Pos2::new(420.0, 254.0), Pos2::new(241.0, 19.0));
        wait_until(&mut app, &ctx, &mut time, |a| !a.loading, "recarregar apos arrastar p/ aba");
        assert!(base.join("outra/a.txt").exists(), "arrastar para aba moveu");
        assert!(!base.join("a.txt").exists());
        key(&mut app, &ctx, &mut time, egui::Key::W, true);
        wait_loaded(&mut app, &ctx, &mut time);
        assert_eq!(app.tabs.len(), 1, "ctrl+w fecha");
        assert!(app.current.ends_with("outra"), "ficou na aba restante");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn busca_recursiva_e_tema() {
        let base = std::env::temp_dir().join(format!(
            "explora-busca-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("sub/interna")).unwrap();
        fs::write(base.join("alvo-raiz.txt"), "a").unwrap();
        fs::write(base.join("sub/alvo-meio.txt"), "b").unwrap();
        fs::write(base.join("sub/interna/alvo-fundo.txt"), "c").unwrap();
        fs::write(base.join("outro.txt"), "d").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        app.search = "alvo".to_owned();
        frame(&mut app, &ctx, time, vec![]);
        assert_eq!(app.visible_entries().len(), 1, "sem subpastas so a raiz");
        app.recursive_search = true;
        wait_until(
            &mut app,
            &ctx,
            &mut time,
            |a| a.search_results.as_ref().map(|r| r.len()) == Some(3),
            "busca recursiva encontra 3",
        );
        assert_eq!(app.visible_entries().len(), 3);
        // Tema claro liga e persiste nas preferencias
        app.light_theme = true;
        apply_theme(&ctx, true);
        assert!(LIGHT_THEME.load(std::sync::atomic::Ordering::Relaxed));
        frame(&mut app, &ctx, time, vec![]);
        apply_theme(&ctx, false);
        app.light_theme = false;
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn compactar_e_descompactar() {
        let base = std::env::temp_dir().join(format!(
            "explora-zip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("pasta")).unwrap();
        fs::write(base.join("pasta/a.txt"), "conteudo-a").unwrap();
        fs::write(base.join("b.txt"), "conteudo-b").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        app.compress(vec![base.join("pasta"), base.join("b.txt")], false);
        wait_until(&mut app, &ctx, &mut time, |a| a.archive_rx.is_none() && !a.loading, "zip pronto");
        assert!(base.join("arquivos.zip").exists(), "zip criado: {}", app.status);
        app.compress(vec![base.join("b.txt")], true);
        wait_until(&mut app, &ctx, &mut time, |a| a.archive_rx.is_none() && !a.loading, "tar pronto");
        assert!(base.join("b.tar.gz").exists(), "tar.gz criado");
        // Apaga originais e descompacta o zip
        fs::remove_dir_all(base.join("pasta")).unwrap();
        fs::remove_file(base.join("b.txt")).unwrap();
        app.extract_archive(base.join("arquivos.zip"));
        wait_until(&mut app, &ctx, &mut time, |a| a.archive_rx.is_none() && !a.loading, "extraido");
        assert_eq!(fs::read_to_string(base.join("pasta/a.txt")).unwrap(), "conteudo-a");
        assert_eq!(fs::read_to_string(base.join("b.txt")).unwrap(), "conteudo-b");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn desfazer_renomear_e_mover() {
        let base = std::env::temp_dir().join(format!(
            "explora-undo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("destino")).unwrap();
        fs::write(base.join("a.txt"), "a").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.clone()));
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        // Renomear via dialogo e desfazer
        app.open_dialog(Dialog::Rename(base.join("a.txt")), "b.txt");
        app.confirm_dialog();
        wait_loaded(&mut app, &ctx, &mut time);
        assert!(base.join("b.txt").exists());
        key(&mut app, &ctx, &mut time, egui::Key::Z, true);
        wait_loaded(&mut app, &ctx, &mut time);
        assert!(base.join("a.txt").exists(), "desfez renomear");
        // Mover via transfer e desfazer
        assert!(app.transfer(&[base.join("a.txt")], &base.join("destino"), true));
        wait_loaded(&mut app, &ctx, &mut time);
        assert!(base.join("destino/a.txt").exists());
        key(&mut app, &ctx, &mut time, egui::Key::Z, true);
        wait_loaded(&mut app, &ctx, &mut time);
        assert!(base.join("a.txt").exists(), "desfez mover");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn permissoes_editaveis() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!(
            "explora-perm-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();
        let file = base.join("script.sh");
        fs::write(&file, "#!/bin/sh\n").unwrap();
        super::set_permissions(&file, 0o755).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
        super::set_permissions(&file, 0o600).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn painel_duplo_arrastar() {
        let base = std::env::temp_dir().join(format!(
            "explora-dual-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(base.join("esquerda")).unwrap();
        fs::create_dir_all(base.join("direita")).unwrap();
        fs::write(base.join("esquerda/a.txt"), "a").unwrap();
        let ctx = egui::Context::default();
        crate::setup_style(&ctx);
        let mut app = Explora::new(Some(base.join("esquerda")));
        app.view = ViewMode::List;
        app.sort_by = SortBy::Name;
        app.ascending = true;
        let mut time = 0.0;
        wait_loaded(&mut app, &ctx, &mut time);
        key(&mut app, &ctx, &mut time, egui::Key::F3, false);
        assert!(app.dual_pane, "f3 abre painel duplo");
        app.pane2_current = base.join("direita");
        app.reload_pane2();
        frame(&mut app, &ctx, time, vec![]);
        // Arrasta a.txt da lista principal para o painel direito
        drag(&mut app, &ctx, &mut time, Pos2::new(420.0, 216.0), Pos2::new(1000.0, 320.0));
        wait_until(&mut app, &ctx, &mut time, |a| !a.loading, "recarregar apos arrastar");
        assert!(base.join("direita/a.txt").exists(), "moveu para o outro painel");
        assert!(!base.join("esquerda/a.txt").exists());
        key(&mut app, &ctx, &mut time, egui::Key::F3, false);
        assert!(!app.dual_pane, "f3 fecha");
        let _ = fs::remove_dir_all(&base);
    }

}

/// Comando filho sem as variáveis que o AppImage injeta (bibliotecas
/// próprias etc.). Sem isso, o programa que abre o arquivo herda o
/// ambiente do AppImage e pode nem iniciar — falha silenciosa.
fn clean_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    for var in [
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "QT_PLUGIN_PATH",
        "GDK_PIXBUF_MODULE_FILE",
        "GSETTINGS_SCHEMA_DIR",
        "XDG_DATA_DIRS_APPIMAGE",
    ] {
        cmd.env_remove(var);
    }
    cmd
}
