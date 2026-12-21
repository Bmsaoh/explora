//! Compactar/descompactar ZIP e tar.gz, com proteção contra zip-slip.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub fn is_archive(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.ends_with(".zip")
        || name.ends_with(".tar.gz")
        || name.ends_with(".tgz")
        || name.ends_with(".tar")
}

fn collect_files(base: &Path, path: &Path, out: &mut Vec<(PathBuf, String)>) {
    if path.is_dir() {
        if let Ok(read) = std::fs::read_dir(path) {
            for item in read.flatten() {
                collect_files(base, &item.path(), out);
            }
        }
    } else if let Ok(rel) = path.strip_prefix(base) {
        out.push((path.to_path_buf(), rel.to_string_lossy().replace('\\', "/")));
    }
}

fn gather(sources: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for source in sources {
        let parent = source.parent().unwrap_or(Path::new("/"));
        collect_files(parent, source, &mut files);
    }
    files
}

pub fn compress_zip(sources: &[PathBuf], dest: &Path) -> Result<(), String> {
    let file = File::create(dest).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (path, name) in gather(sources) {
        zip.start_file(&name, options).map_err(|e| e.to_string())?;
        let mut input = File::open(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut input, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn compress_tar_gz(sources: &[PathBuf], dest: &Path) -> Result<(), String> {
    let file = File::create(dest).map_err(|e| e.to_string())?;
    let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut tar = tar::Builder::new(encoder);
    for (path, name) in gather(sources) {
        tar.append_path_with_name(&path, &name)
            .map_err(|e| e.to_string())?;
    }
    tar.into_inner()
        .map_err(|e| e.to_string())?
        .finish()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn safe_join(dest_dir: &Path, name: &str) -> Option<PathBuf> {
    let mut out = dest_dir.to_path_buf();
    for part in Path::new(name).components() {
        match part {
            std::path::Component::Normal(part) => out.push(part),
            _ => return None,
        }
    }
    Some(out)
}

pub fn extract(archive: &Path, dest_dir: &Path) -> Result<usize, String> {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut count = 0;
    if name.ends_with(".zip") {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let Some(out) = safe_join(dest_dir, entry.name()) else {
                continue;
            };
            if entry.is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut buffer = Vec::new();
                entry.read_to_end(&mut buffer).map_err(|e| e.to_string())?;
                File::create(&out)
                    .and_then(|mut f| f.write_all(&buffer))
                    .map_err(|e| e.to_string())?;
                count += 1;
            }
        }
    } else {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        let reader: Box<dyn Read> = if name.ends_with(".tar") {
            Box::new(file)
        } else {
            Box::new(flate2::read::GzDecoder::new(file))
        };
        let mut tar = tar::Archive::new(reader);
        for entry in tar.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path().map_err(|e| e.to_string())?.into_owned();
            let Some(out) = safe_join(dest_dir, &path.to_string_lossy()) else {
                continue;
            };
            if entry.header().entry_type().is_dir() {
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            } else {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut buffer = Vec::new();
                entry.read_to_end(&mut buffer).map_err(|e| e.to_string())?;
                File::create(&out)
                    .and_then(|mut f| f.write_all(&buffer))
                    .map_err(|e| e.to_string())?;
                count += 1;
            }
        }
    }
    Ok(count)
}
