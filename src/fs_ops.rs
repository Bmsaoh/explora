//! Operações de sistema de arquivos: listagem, cópia, lixeira (freedesktop),
//! espaço livre e formatação de tamanhos/datas.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    /// Nome em minúsculas, pré-computado para busca e ordenação sem alocar.
    /// O nome em si sai do caminho (name()), sem duplicar alocação.
    pub name_lower: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    // Sem extensao/rotulos pre-computados: eram 3 alocacoes por arquivo
    // (60 mil numa pasta de 20 mil). Extensao sai do nome e os rotulos
    // sao formatados so para as linhas visiveis.
}

impl Entry {
    pub fn folder(path: PathBuf) -> Entry {
        let name_lower = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        Entry {
            name_lower,
            path,
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: None,
        }
    }

    pub fn name(&self) -> std::borrow::Cow<'_, str> {
        match self.path.file_name() {
            Some(n) => n.to_string_lossy(),
            None => std::borrow::Cow::Borrowed("/"),
        }
    }

    /// Extensao sem ponto, direto do nome (sem alocar).
    pub fn extension(&self) -> &str {
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        match name.rfind('.') {
            Some(i) if i > 0 => &name[i + 1..],
            _ => "",
        }
    }

    pub fn size_label(&self) -> String {
        if self.is_dir {
            "—".to_owned()
        } else {
            human_size(self.size)
        }
    }

    pub fn date_label(&self) -> String {
        format_date(self.modified)
    }

    pub fn type_label(&self) -> String {
        if self.is_dir {
            if self.is_symlink {
                "Pasta (link)".to_owned()
            } else {
                "Pasta".to_owned()
            }
        } else if self.extension().is_empty() {
            "Arquivo".to_owned()
        } else {
            format!("Arquivo .{}", self.extension())
        }
    }
}

/// Lista o conteúdo de uma pasta. Itens ilegíveis são ignorados em vez de
/// derrubar a listagem inteira (comum em /proc, /sys etc.).
///
/// Custo por item: um único stat (o tipo vem do próprio readdir, sem stat
/// extra para detectar link simbólico). Em pastas grandes os metadados são
/// coletados em paralelo, como fazem Dolphin (KIO) e yazi (I/O assíncrono).
pub fn list_dir(dir: &Path) -> Result<Vec<Entry>, String> {
    let read = fs::read_dir(dir)
        .map_err(|e| format!("Não foi possível abrir {}: {e}", dir.display()))?;
    let items: Vec<fs::DirEntry> = read.flatten().collect();

    const PARALLEL_THRESHOLD: usize = 2_000;
    if items.len() < PARALLEL_THRESHOLD {
        return Ok(items.iter().map(entry_from).collect());
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(2, 8);
    let chunk = items.len().div_ceil(threads);
    let mut entries = Vec::with_capacity(items.len());
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(entry_from).collect::<Vec<_>>()))
            .collect();
        for handle in handles {
            if let Ok(part) = handle.join() {
                entries.extend(part);
            }
        }
    });
    Ok(entries)
}

fn entry_from(item: &fs::DirEntry) -> Entry {
    let path = item.path();
    let name = item.file_name().to_string_lossy().into_owned();
    // file_type() vem do readdir: não custa um stat.
    let is_symlink = item
        .file_type()
        .map(|t| t.is_symlink())
        .unwrap_or(false);
    // metadata() segue o link: um link para pasta navega como pasta.
    let meta = item.metadata().ok();
    let (is_dir, size, modified) = match &meta {
        Some(m) => (
            m.is_dir(),
            if m.is_dir() { 0 } else { m.len() },
            m.modified().ok(),
        ),
        None => (false, 0, None),
    };
    Entry {
        name_lower: name.to_lowercase(),
        path,
        is_dir,
        is_symlink,
        size,
        modified,
    }
}

/// Comparação "natural" de nomes (arquivo-2 antes de arquivo-10),
/// como Dolphin/Nautilus/Thunar.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut ai, mut bi) = (a.char_indices().peekable(), b.char_indices().peekable());
    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&(_, ac)), Some(&(_, bc))) => {
                if ac.is_ascii_digit() && bc.is_ascii_digit() {
                    // Compara os blocos de dígitos pelo valor numérico:
                    // primeiro sem zeros à esquerda (mais dígitos = maior),
                    // depois lexicograficamente.
                    let mut a_digits = String::new();
                    while let Some(&(_, c)) = ai.peek() {
                        if !c.is_ascii_digit() {
                            break;
                        }
                        a_digits.push(c);
                        ai.next();
                    }
                    let mut b_digits = String::new();
                    while let Some(&(_, c)) = bi.peek() {
                        if !c.is_ascii_digit() {
                            break;
                        }
                        b_digits.push(c);
                        bi.next();
                    }
                    let a_trim = a_digits.trim_start_matches('0');
                    let b_trim = b_digits.trim_start_matches('0');
                    match a_trim.len().cmp(&b_trim.len()).then_with(|| a_trim.cmp(b_trim)) {
                        Ordering::Equal => continue,
                        other => return other,
                    }
                }
                match ac.cmp(&bc) {
                    Ordering::Equal => {
                        ai.next();
                        bi.next();
                    }
                    other => return other,
                }
            }
        }
    }
}

/// Tamanho total (bytes) de um arquivo ou pasta, para barra de progresso.
pub fn total_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::read_dir(path)
            .map(|read| read.flatten().map(|e| total_size(&e.path())).sum())
            .unwrap_or(0)
    } else {
        meta.len()
    }
}

/// Cópia recursiva com progresso e cancelamento, para rodar em thread
/// separada sem travar a interface (o KIO do Dolphin faz o mesmo).
/// `progress` recebe os bytes copiados até agora.
pub fn copy_recursive_progress(
    src: &Path,
    dst: &Path,
    cancelled: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), String> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&target, dst).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for item in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            if cancelled.load(Ordering::Relaxed) {
                return Err("cancelado".to_owned());
            }
            copy_recursive_progress(&item.path(), &dst.join(item.file_name()), cancelled, progress)?;
        }
        return Ok(());
    }
    let mut input = fs::File::open(src).map_err(|e| e.to_string())?;
    let mut output = fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        if cancelled.load(Ordering::Relaxed) {
            drop(output);
            let _ = fs::remove_file(dst);
            return Err("cancelado".to_owned());
        }
        let read = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|e| e.to_string())?;
        progress(read as u64);
    }
    // Preserva permissões e data de modificação quando possível.
    let _ = fs::set_permissions(dst, meta.permissions());
    Ok(())
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Primeira variante existente entre os nomes em português e inglês que o
/// xdg-user-dirs costuma criar (Documentos/Documents, Imagens/Pictures...).
/// Pastas do usuario segundo o padrao freedesktop (xdg-user-dirs):
/// le ~/.config/user-dirs.dirs, que cada distro/ambiente gera no idioma
/// do usuario (Documentos, Documents, Dokumente...). Sem isso, um
/// sistema em outro idioma mostraria a barra lateral vazia.
pub fn xdg_user_dirs(
    home: &Path,
    config_home: Option<&Path>,
) -> std::collections::HashMap<String, PathBuf> {
    let mut dirs = std::collections::HashMap::new();
    let config = config_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".config"));
    let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs")) else {
        return dirs;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let path = value.replace("$HOME", &home.display().to_string());
        dirs.insert(key.trim().to_owned(), PathBuf::from(path));
    }
    dirs
}

pub fn user_folder(home: &Path, candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(|name| home.join(name))
        .find(|p| p.is_dir())
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

/// Data/hora local via localtime_r (sem dependencia de calendario).
fn local_parts(time: SystemTime) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let secs = match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as libc::time_t,
        Err(e) => -(e.duration().as_secs() as libc::time_t),
    };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return None;
    }
    Some((
        tm.tm_year + 1900,
        (tm.tm_mon + 1) as u32,
        tm.tm_mday as u32,
        tm.tm_hour as u32,
        tm.tm_min as u32,
        tm.tm_sec as u32,
    ))
}

pub fn format_date(time: Option<SystemTime>) -> String {
    match time.and_then(local_parts) {
        Some((y, mo, d, h, mi, _)) => format!("{d:02}/{mo:02}/{y} {h:02}:{mi:02}"),
        None => "—".to_owned(),
    }
}

/// Espaço livre (para usuário sem privilégios) do sistema de arquivos de `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return None;
    }
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// Gera um destino que ainda não existe: "nome (cópia).txt", "nome (2).txt"...
pub fn unique_destination(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_owned());
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    // Arquivos ocultos tipo ".bashrc": file_stem devolve ".bashrc" inteiro.
    for n in 1..1000 {
        let label = if n == 1 {
            format!("{stem} (cópia){ext}")
        } else {
            format!("{stem} ({n}){ext}")
        };
        let candidate = dir.join(label);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem} (cópia de {epoch}){ext}", epoch = epoch_secs()))
}

fn epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&target, dst).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for item in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            copy_recursive(&item.path(), &dst.join(item.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(src, dst).map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn remove_recursive(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

/// Move para a lixeira seguindo a especificação freedesktop
/// (~/.local/share/Trash), para o item poder ser restaurado por outros
/// gerenciadores de arquivos.
pub fn move_to_trash_in(path: &Path, root: Option<&Path>) -> Result<PathBuf, String> {
    let trash_root = root.map(|r| r.to_path_buf()).unwrap_or_else(|| {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share"))
            .join("Trash")
    });
    let files_dir = trash_root.join("files");
    let info_dir = trash_root.join("info");
    fs::create_dir_all(&files_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&info_dir).map_err(|e| e.to_string())?;

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| "Caminho inválido para a lixeira".to_owned())?;
    let destination = unique_destination(&files_dir, &name);
    let stored_name = destination
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.clone());

    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    };
    let deletion_date = local_parts(SystemTime::now())
        .map(|(y, mo, d, h, mi, se)| format!("{y}-{mo:02}-{d:02}T{h:02}:{mi:02}:{se:02}"))
        .unwrap_or_default();
    let info = format!(
        "[Trash Info]\nPath={}\nDeletionDate={deletion_date}\n",
        percent_encode_path(&absolute)
    );
    fs::write(info_dir.join(format!("{stored_name}.trashinfo")), info)
        .map_err(|e| e.to_string())?;

    // rename falha entre sistemas de arquivos diferentes: copia e apaga.
    if fs::rename(path, &destination).is_err() {
        copy_recursive(path, &destination)?;
        remove_recursive(path)?;
    }
    Ok(destination)
}

fn percent_encode_path(path: &Path) -> String {
    let mut out = String::new();
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Pontos de montagem "de usuário" (pendrives, discos externos) via /proc/mounts.
pub fn removable_mounts() -> Vec<PathBuf> {
    let Ok(content) = fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let mut mounts = Vec::new();
    for line in content.lines() {
        let mut fields = line.split_whitespace();
        let _device = fields.next();
        let Some(mount_point) = fields.next() else { continue };
        // /proc/mounts escapa espaços como \040
        let mount_point = mount_point.replace("\\040", " ");
        let interesting = mount_point.starts_with("/run/media/")
            || mount_point.starts_with("/media/")
            || mount_point.starts_with("/mnt/");
        if interesting && Path::new(&mount_point).is_dir() {
            mounts.push(PathBuf::from(mount_point));
        }
    }
    mounts.sort();
    mounts.dedup();
    mounts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamanhos_legiveis() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1,5 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5,0 MB");
    }

    #[test]
    fn destino_unico_quando_existe() {
        let dir = std::env::temp_dir().join(format!("explora-teste-{}", epoch_secs()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("nota.txt"), "x").unwrap();
        let destino = unique_destination(&dir, "nota.txt");
        assert_eq!(destino.file_name().unwrap(), "nota (cópia).txt");
        let livre = unique_destination(&dir, "outro.txt");
        assert_eq!(livre.file_name().unwrap(), "outro.txt");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn le_pastas_xdg_do_usuario() {
        let home = std::env::temp_dir().join(format!("explora-xdg-test-{}", std::process::id()));
        let config = home.join(".config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("user-dirs.dirs"),
            "# comentario\nXDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\nXDG_PICTURES_DIR=\"$HOME/Imagens\"\n",
        )
        .unwrap();
        let dirs = xdg_user_dirs(&home, Some(&config));
        assert_eq!(dirs["XDG_DOCUMENTS_DIR"], home.join("Dokumente"));
        assert_eq!(dirs["XDG_PICTURES_DIR"], home.join("Imagens"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn ordenacao_natural() {
        use std::cmp::Ordering;
        assert_eq!(natural_cmp("arquivo-2.txt", "arquivo-10.txt"), Ordering::Less);
        assert_eq!(natural_cmp("arquivo-10.txt", "arquivo-2.txt"), Ordering::Greater);
        assert_eq!(natural_cmp("a01b", "a1b"), Ordering::Equal);
        assert_eq!(natural_cmp("foto9", "foto10"), Ordering::Less);
        assert_eq!(natural_cmp("abc", "abd"), Ordering::Less);
        assert_eq!(natural_cmp("a2b", "a2c"), Ordering::Less);
        assert_eq!(natural_cmp("a2", "a2b"), Ordering::Less);
    }

    #[test]
    fn codifica_caminho_da_lixeira() {
        assert_eq!(
            percent_encode_path(Path::new("/home/usuario/Meus arquivos/a#b.txt")),
            "/home/usuario/Meus%20arquivos/a%23b.txt"
        );
    }

    #[test]
    fn parse_desktop_respeita_mime() {
        let content = "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\nMimeType=text/plain;image/*;\n";
        assert!(parse_desktop(content, "text/plain").is_some());
        assert!(parse_desktop(content, "image/png").is_some());
        assert!(parse_desktop(content, "video/mp4").is_none());
        let hidden = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nMimeType=text/plain;\nNoDisplay=true\n";
        assert!(parse_desktop(hidden, "text/plain").is_none());
    }

    #[test]
    fn split_exec_troca_campo() {
        let parts = split_exec("editor --flag %f", Path::new("/tmp/a b.txt"));
        assert_eq!(parts, vec!["editor", "--flag", "/tmp/a b.txt"]);
        let parts = split_exec("viewer %U", Path::new("/tmp/a b.jpg"));
        assert_eq!(parts, vec!["viewer", "file:///tmp/a%20b.jpg"]);
        let parts = split_exec("editor", Path::new("/tmp/a.txt"));
        assert_eq!(parts, vec!["editor", "/tmp/a.txt"]);
    }

}

/// Tipo MIME aproximado pela extensão (para o "Abrir com...").
pub fn mime_for_extension(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "toml" | "yaml" | "yml" | "json"
        | "xml" | "csv" | "sh" | "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "java"
        | "html" | "htm" | "css" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/x-wav",
        "opus" => "audio/opus",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "xz" => "application/x-xz",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "doc" => "application/msword",
        "docx" => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "iso" => "application/x-cd-image",
        "AppImage" | "appimage" => "application/x-executable",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct DesktopApp {
    pub name: String,
    pub exec: String,
    pub id: String,
    pub icon: String,
}

/// Lê um arquivo .desktop e devolve o app se ele abre o tipo MIME dado.
pub fn parse_desktop(content: &str, mime: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let (mut name, mut exec, mut mimes, mut no_display, mut is_app, mut icon) =
        (None, None, String::new(), false, false, String::new());
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Name" if name.is_none() => name = Some(value.trim().to_owned()),
                "Exec" => exec = Some(value.trim().to_owned()),
                "MimeType" => mimes = value.trim().to_owned(),
                "Icon" => icon = value.trim().to_owned(),
                "NoDisplay" => no_display = value.trim() == "true",
                "Type" => is_app = value.trim() == "Application",
                _ => {}
            }
        }
    }
    if no_display || !is_app {
        return None;
    }
    let family = mime.split('/').next().unwrap_or("");
    let matches = mimes
        .split(';')
        .any(|m| m == mime || m == format!("{family}/*"));
    if !matches {
        return None;
    }
    Some(DesktopApp {
        name: name?,
        exec: exec?,
        id: String::new(),
        icon,
    })
}

/// Pastas onde o sistema guarda os .desktop dos programas instalados.
pub fn applications_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home).join("applications"));
    }
    dirs.push(home_dir().join(".local/share/applications"));
    dirs.push(home_dir().join(".local/share/flatpak/exports/share/applications"));
    if let Some(data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
        for dir in std::env::split_paths(&data_dirs) {
            dirs.push(dir.join("applications"));
        }
    }
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

/// Programas instalados que abrem este arquivo (para o "Abrir com...").
pub fn apps_for_file(path: &Path, dirs: &[PathBuf]) -> Vec<DesktopApp> {
    let Some(mime) = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(mime_for_extension)
    else {
        return Vec::new();
    };
    let mut apps: Vec<DesktopApp> = Vec::new();
    for dir in dirs {
        let Ok(read) = fs::read_dir(dir) else { continue };
        for entry in read.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&p) else {
                continue;
            };
            if let Some(mut app) = parse_desktop(&content, mime) {
                app.id = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !apps.iter().any(|a| a.name == app.name) {
                    apps.push(app);
                }
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

/// Todos os programas instalados (para o "Outro programa...").
pub fn all_apps(dirs: &[PathBuf]) -> Vec<DesktopApp> {
    let mut apps: Vec<DesktopApp> = Vec::new();
    for dir in dirs {
        let Ok(read) = fs::read_dir(dir) else { continue };
        for entry in read.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&p) else {
                continue;
            };
            // Mime coringa: parse_desktop aceita se o app declara qualquer tipo;
            // para listar todos, tentamos com um tipo comum e, se falhar,
            // lemos nome/exec direto.
            let app = parse_desktop(&content, "application/octet-stream")
                .or_else(|| parse_desktop_any(&content));
            if let Some(mut app) = app {
                app.id = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !apps.iter().any(|a| a.name == app.name) {
                    apps.push(app);
                }
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn parse_desktop_any(content: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let (mut name, mut exec, mut no_display, mut is_app, mut icon) =
        (None, None, false, false, String::new());
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Name" if name.is_none() => name = Some(value.trim().to_owned()),
                "Exec" => exec = Some(value.trim().to_owned()),
                "Icon" => icon = value.trim().to_owned(),
                "NoDisplay" => no_display = value.trim() == "true",
                "Type" => is_app = value.trim() == "Application",
                _ => {}
            }
        }
    }
    if no_display || !is_app {
        return None;
    }
    Some(DesktopApp {
        name: name?,
        exec: exec?,
        id: String::new(),
        icon,
    })
}

/// Quebra a linha Exec de um .desktop em programa + argumentos,
/// trocando %f/%F/%u/%U pelo caminho do arquivo.
/// Resolve o Icon= de um .desktop para um PNG do tema de icones.
pub fn find_app_icon(icon: &str) -> Option<PathBuf> {
    if icon.is_empty() {
        return None;
    }
    let direct = Path::new(icon);
    if direct.is_absolute() {
        return if direct.exists() && (icon.ends_with(".png") || icon.ends_with(".svg")) {
            Some(direct.to_path_buf())
        } else {
            None
        };
    }
    let name = icon
        .strip_suffix(".png")
        .or_else(|| icon.strip_suffix(".svg"))
        .unwrap_or(icon);
    icon_index().get(name).cloned()
}

/// Índice nome -> arquivo de todos os temas de ícones instalados,
/// montado uma vez. Cobre qualquer tema, não só os conhecidos.
fn icon_index() -> &'static std::collections::HashMap<String, PathBuf> {
    static INDEX: std::sync::OnceLock<std::collections::HashMap<String, PathBuf>> =
        std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        let mut bases = vec![
            home_dir().join(".local/share/icons"),
            home_dir().join(".icons"),
            PathBuf::from("/usr/share/icons"),
            PathBuf::from("/usr/local/share/icons"),
            PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            home_dir().join(".local/share/flatpak/exports/share/icons"),
        ];
        if let Some(data_dirs) = std::env::var_os("XDG_DATA_DIRS") {
            for dir in std::env::split_paths(&data_dirs) {
                bases.push(dir.join("icons"));
            }
        }
        // Preferência: PNG 64 > SVG vetorial > outros tamanhos.
        let subs = [
            "64x64/apps",
            "apps/64",
            "scalable/apps",
            "apps/scalable",
            "48x48/apps",
            "apps/48",
            "128x128/apps",
            "apps/128",
            "32x32/apps",
            "apps/32",
            "256x256/apps",
            "apps/256",
        ];
        let mut index: std::collections::HashMap<String, PathBuf> =
            std::collections::HashMap::new();
        for base in &bases {
            let Ok(themes) = fs::read_dir(base) else {
                continue;
            };
            for theme in themes.flatten() {
                let theme_path = theme.path();
                if !theme_path.is_dir() {
                    continue;
                }
                for sub in subs {
                    let dir = theme_path.join(sub);
                    let Ok(files) = fs::read_dir(&dir) else {
                        continue;
                    };
                    for file in files.flatten() {
                        let path = file.path();
                        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                        if ext != "png" && ext != "svg" {
                            continue;
                        }
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            index.entry(stem.to_owned()).or_insert(path);
                        }
                    }
                }
            }
        }
        for dir in ["/usr/share/pixmaps", "/usr/local/share/pixmaps"] {
            if let Ok(files) = fs::read_dir(dir) {
                for file in files.flatten() {
                    let path = file.path();
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if ext != "png" && ext != "svg" {
                        continue;
                    }
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        index.entry(stem.to_owned()).or_insert(path);
                    }
                }
            }
        }
        index
    })
}

pub fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(*byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

pub fn split_exec(exec: &str, path: &Path) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in exec.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    let path_str = path.display().to_string();
    // %u/%U esperam URI file:// (especificacao freedesktop); %f/%F, caminho.
    let uri = file_uri(path);
    let mut replaced = false;
    for part in parts.iter_mut() {
        match part.as_str() {
            "%f" | "%F" => {
                *part = path_str.clone();
                replaced = true;
            }
            "%u" | "%U" => {
                *part = uri.clone();
                replaced = true;
            }
            _ if part.contains("%f") || part.contains("%u") => {
                *part = part.replace("%f", &path_str).replace("%u", &uri);
                replaced = true;
            }
            _ => {}
        }
    }
    // códigos de campo que não usamos (%i, %c, %k...)
    parts.retain(|p| !(p.starts_with('%') && p.len() == 2));
    if !replaced && !parts.is_empty() {
        parts.push(path_str);
    }
    parts
}


/// Busca recursiva por nome (sem seguir links), com teto de resultados.
pub fn search_recursive(
    root: &Path,
    needle: &str,
    show_hidden: bool,
    cap: usize,
) -> Vec<Entry> {
    let mut results = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            if results.len() >= cap {
                return results;
            }
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let is_dir = item.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if name.to_lowercase().contains(needle) {
                results.push(entry_from(&item));
            }
            if is_dir {
                stack.push(path);
            }
        }
    }
    results
}
