//! Registro global de repositórios indexados (`registry.json` em
//! `registry_dir()`): upsert idempotente por `path`, ordenado por `name`,
//! gravação atômica (tmp + rename no mesmo dir).

use crate::meta::IndexMeta;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Mesmos campos de `IndexMeta` — alias de tipo (spec: `pub type RegistryEntry
/// = IndexMeta;`).
pub type RegistryEntry = IndexMeta;

/// `$CARTOENGRAM_HOME` ou `~/.cartoengram` (via `HOME`). Resolvida apenas
/// aqui — `upsert_repo`/`list_repos` recebem `dir: &Path` explícito e nunca
/// leem env diretamente (consumido pela CLI na Task 6).
pub fn registry_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("CARTOENGRAM_HOME") {
        return PathBuf::from(home);
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(".cartoengram")
}

fn registry_path(dir: &Path) -> PathBuf {
    dir.join("registry.json")
}

/// Lê `registry.json`; arquivo ausente (`NotFound`, primeiro run) → `[]`
/// silenciosamente; QUALQUER outro erro de leitura (permissão negada, path é
/// um diretório, etc.) → aviso em stderr e recomeça de `[]`, mas NUNCA
/// silenciosamente — combinado com a gravação atômica de `upsert_repo`
/// (tmp+rename), tratar um erro transitório (ex.: permissão) como "vazio" sem
/// aviso apagaria um registro existente e legível sem qualquer sinal, o mesmo
/// anti-padrão que o caminho de JSON corrompido abaixo já evita.
fn read_registry(dir: &Path) -> Vec<RegistryEntry> {
    let path = registry_path(dir);
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            eprintln!(
                "aviso: não foi possível ler o registro em '{}' ({e}); recomeçando de uma lista vazia",
                path.display()
            );
            return Vec::new();
        }
    };
    match serde_json::from_str::<Vec<RegistryEntry>>(&raw) {
        Ok(entries) => entries,
        Err(e) => {
            eprintln!(
                "aviso: registro corrompido em '{}' ({e}); recomeçando de uma lista vazia",
                path.display()
            );
            Vec::new()
        }
    }
}

/// Grava `registry.json` atomicamente: escreve em arquivo temporário no mesmo
/// diretório e faz `rename` (atômico no mesmo filesystem).
fn write_registry_atomic(dir: &Path, entries: &[RegistryEntry]) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(entries)?;
    let tmp_path = dir.join(format!("registry.json.tmp.{}", std::process::id()));
    std::fs::write(&tmp_path, json)?;
    std::fs::rename(&tmp_path, registry_path(dir))?;
    Ok(())
}

/// Insere ou substitui (por `path`) a entrada no registro, ordena por `name` e
/// grava atomicamente.
pub fn upsert_repo(dir: &Path, entry: RegistryEntry) -> anyhow::Result<()> {
    let mut entries = read_registry(dir);
    entries.retain(|e| e.path != entry.path);
    entries.push(entry);
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    write_registry_atomic(dir, &entries)
}

/// Lista todas as entradas do registro (corrompido → `[]` com aviso, nunca
/// erro).
pub fn list_repos(dir: &Path) -> anyhow::Result<Vec<RegistryEntry>> {
    Ok(read_registry(dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::{IndexMeta, IndexStats, git_head, iso8601_utc_now, write_meta};

    fn entry(name: &str, path: &str) -> IndexMeta {
        IndexMeta {
            name: name.into(),
            path: path.into(),
            last_commit: Some("abc123".into()),
            indexed_at: iso8601_utc_now(),
            stats: IndexStats {
                files: 1,
                nodes: 2,
                edges: 3,
                embeddings: Some(0),
            },
        }
    }

    #[test]
    fn upsert_is_idempotent_by_path_and_sorted() {
        let dir = tempfile::tempdir().unwrap();
        upsert_repo(dir.path(), entry("bbb", "/x/bbb")).unwrap();
        upsert_repo(dir.path(), entry("aaa", "/x/aaa")).unwrap();
        upsert_repo(dir.path(), entry("bbb2", "/x/bbb")).unwrap(); // mesmo path substitui
        let l = list_repos(dir.path()).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "aaa");
        assert_eq!(l[1].name, "bbb2");
    }

    #[test]
    fn read_error_other_than_missing_does_not_panic_or_silently_wipe() {
        // `registry.json` como DIRETÓRIO (não arquivo): `read_to_string` falha
        // com um erro que NÃO é `NotFound` (tipicamente `IsADirectory`/`Other`
        // dependendo da plataforma) — deve cair no ramo de aviso (não no de
        // "primeiro run"), sem panicar. A escrita atômica subsequente
        // (tmp+rename para cima de um diretório existente) pode falhar — o que
        // importa aqui é que `read_registry` nunca confundiu "erro de leitura"
        // com "registro vazio de primeiro run" sem avisar, e que nada panica.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("registry.json")).unwrap();
        let result = std::panic::catch_unwind(|| upsert_repo(dir.path(), entry("a", "/a")));
        assert!(
            result.is_ok(),
            "upsert_repo não deve panicar quando registry.json é um diretório"
        );
    }

    #[test]
    fn corrupt_registry_recovers_with_warning_not_wipe() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("registry.json"), "{ not json !!").unwrap();
        upsert_repo(dir.path(), entry("a", "/a")).unwrap();
        assert_eq!(list_repos(dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn meta_roundtrip_and_iso_format() {
        let dir = tempfile::tempdir().unwrap();
        let m = entry("n", "/p");
        write_meta(dir.path(), &m).unwrap();
        let raw = std::fs::read_to_string(dir.path().join("cartoengram.json")).unwrap();
        assert!(raw.contains("\"lastCommit\""), "camelCase");
        let iso = iso8601_utc_now();
        assert!(
            iso.len() == 20 && iso.ends_with('Z') && iso.contains('T'),
            "{iso}"
        );
    }

    #[test]
    fn git_head_none_outside_repo() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(git_head(dir.path()), None);
    }
}
