use crate::languages::Lang;
use anyhow::{Context, bail};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ScannedFile {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub lang: Lang,
    pub size: u64,
}

#[derive(Debug)]
pub struct ScanOutput {
    pub files: Vec<ScannedFile>,
    pub skipped_too_large: u32,
}

/// Walker com `.gitignore` (mesmo sem repo git), sem hidden, só extensões
/// suportadas, ordenado por `rel_path` (determinismo do merge — spec §5).
pub fn scan(root: &Path, max_file_size: u64) -> anyhow::Result<ScanOutput> {
    if !root.is_dir() {
        bail!("path não existe ou não é diretório: {}", root.display());
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("sem acesso ao root: {}", root.display()))?;
    let mut files = Vec::new();
    let mut skipped_too_large: u32 = 0;
    let walker = ignore::WalkBuilder::new(&root).require_git(false).build();
    for entry in walker {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(lang) = Lang::from_path(entry.path()) else {
            continue;
        };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if size > max_file_size {
            skipped_too_large += 1;
            continue;
        }
        let rel_path = entry
            .path()
            .strip_prefix(&root)
            .expect("entry sempre sob root")
            .to_string_lossy()
            .replace('\\', "/");
        files.push(ScannedFile {
            rel_path,
            abs_path: entry.path().to_path_buf(),
            lang,
            size,
        });
    }
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(ScanOutput {
        files,
        skipped_too_large,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::create_dir_all(p.join("node_modules/dep")).unwrap();
        std::fs::write(p.join("src/app.ts"), "export function a() {}\n").unwrap();
        std::fs::write(p.join("src/big.ts"), "x".repeat(64)).unwrap();
        std::fs::write(p.join("src/lib.rs"), "pub fn b() {}\n").unwrap();
        std::fs::write(p.join("README.md"), "# doc\n").unwrap();
        std::fs::write(p.join("node_modules/dep/index.js"), "module.exports = 1;\n").unwrap();
        std::fs::write(p.join(".gitignore"), "node_modules/\n").unwrap();
        dir
    }

    #[test]
    fn respects_gitignore_extensions_and_order() {
        let dir = fixture();
        let out = scan(dir.path(), 1_500_000).unwrap();
        let rels: Vec<&str> = out.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(rels, vec!["src/app.ts", "src/big.ts", "src/lib.rs"]);
        assert_eq!(out.files[0].lang, Lang::TypeScript);
        assert_eq!(out.files[2].lang, Lang::Rust);
        assert_eq!(out.skipped_too_large, 0);
    }

    #[test]
    fn caps_file_size() {
        let dir = fixture();
        let out = scan(dir.path(), 32).unwrap();
        let rels: Vec<&str> = out.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(rels, vec!["src/app.ts", "src/lib.rs"]);
        assert_eq!(out.skipped_too_large, 1);
    }

    #[test]
    fn missing_root_is_env_error() {
        assert!(scan(Path::new("/caminho/que/nao/existe"), 1_500_000).is_err());
    }
}
