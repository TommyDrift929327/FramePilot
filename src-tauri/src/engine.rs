use crate::state::{state, AppResult, EngineComponent, EngineInventory};
use tauri::AppHandle;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const ENGINE_OPTISCALER: &str = "OptiScaler";
pub const ENGINE_DLSS_ENABLER: &str = "DLSS Enabler";

pub const DLL_CATEGORIES: &[&str] = &["DLSS", "FSR", "XeSS", "FrameGeneration"];

#[derive(Debug, Clone, Default)]
pub struct DllIndex {
    /// lowercase filename -> full path (first occurrence in persistent data)
    pub by_name: BTreeMap<String, PathBuf>,
    /// all dll/ini/asi files under persistent data (relative to root)
    pub all: Vec<String>,
    pub inventory: EngineInventory,
}

pub fn scan_engines(app: &AppHandle) -> AppResult<DllIndex> {
    let st = state(app)?;
    Ok(scan_paths(Path::new(&st.paths.root)))
}

pub fn scan_paths(root: &Path) -> DllIndex {
    let mut index = DllIndex::default();
    let mut seen_names = BTreeSet::new();
    let mut visited = 0usize;

    let engines_root = root.join("engines");
    let dll_root = root.join("dll");

    if let Ok(entries) = fs::read_dir(&engines_root) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let mut files = Vec::new();
            collect_files(&entry.path(), &engines_root, &mut visited, &mut files);
            if !files.is_empty() {
                index.inventory.engines.push(EngineComponent {
                    name,
                    path: entry.path().to_string_lossy().into_owned(),
                    files,
                });
            }
        }
    } else {
        index.inventory.errors.push("Dossier engines/ illisible".into());
    }

    for category in DLL_CATEGORIES {
        index.inventory.dlls.insert(category.to_string(), Vec::new());
        let cat_dir = dll_root.join(category);
        if let Ok(files) = collect_sorted(&cat_dir, &dll_root, &mut visited) {
            index.inventory.dlls.insert(category.to_string(), files);
        }
    }

    // Index every relevant file under dll/ and engines/ so setup layout variations still work.
    for base in [&dll_root, &engines_root] {
        let mut files = Vec::new();
        collect_files(base, root, &mut visited, &mut files);
        for rel in files {
            index.all.push(rel.clone());
            let full = root.join(&rel);
            if let Some(name) = full.file_name().and_then(|s| s.to_str()) {
                let lower = name.to_lowercase();
                if is_relevant_file(&lower) && seen_names.insert(lower.clone()) {
                    index.by_name.insert(lower, full);
                }
            }
        }
    }
    index.all.sort();
    index.all.dedup();
    index
}

impl DllIndex {
    pub fn has(&self, filename: &str) -> bool {
        self.by_name.contains_key(&filename.to_lowercase())
    }

    pub fn path(&self, filename: &str) -> Option<&PathBuf> {
        self.by_name.get(&filename.to_lowercase())
    }

    pub fn has_optiscaler(&self) -> bool {
        self.has("optiscaler.dll")
    }

    pub fn has_dlss_enabler(&self) -> bool {
        self.has("dlss-enabler.asi")
            || self.has("dlss-enabler.dll")
            || self.has("nvngx-wrapper.dll")
            || self.has("_nvngx.dll")
            || self.has("dlss-enabler-upscaler.dll")
    }
}

fn is_relevant_file(lower: &str) -> bool {
    lower.ends_with(".dll") || lower.ends_with(".asi") || lower.ends_with(".ini")
}

fn collect_files(
    dir: &Path,
    base: &Path,
    visited: &mut usize,
    out: &mut Vec<String>,
) {
    if *visited > 20000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        *visited += 1;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, base, visited, out);
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn collect_sorted(dir: &Path, base: &Path, visited: &mut usize) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    collect_files(dir, base, visited, &mut files);
    files.sort();
    Ok(files)
}
