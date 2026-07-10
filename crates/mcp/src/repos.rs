//! Resolução do parâmetro `repo` das tools via registry global + cache de
//! conexões com reopen-on-swap (spec §6).
//!
//! O `analyze` pode rodar por baixo do servidor aberto: o atomic swap do SP2
//! troca o ARQUIVO `<index>/lbug` (rename), então o handle antigo fica preso ao
//! inode antigo. A detecção é por `(dev, inode)` a cada resolve — barata e sem
//! lock files (anti-pattern do GitNexus banido na spec 001).

use anyhow::{Context, Result};
use cartoengram_store::{IndexMeta, QueryRows, ReadHandle, RegistryEntry};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Repositório resolvido, pronto para uso por uma tool. Clone barato.
#[derive(Debug, Clone)]
pub struct RepoRef {
    pub name: String,
    pub repo_root: PathBuf,
    pub index_dir: PathBuf,
    /// Metadados frescos: relidos do `cartoengram.json` a cada resolve (mudam
    /// pós-swap); fallback para a entrada do registry se o arquivo faltar.
    pub meta: IndexMeta,
    pub handle: Arc<ReadHandle>,
}

struct OpenRepo {
    handle: Arc<ReadHandle>,
    dev: u64,
    ino: u64,
}

pub struct RepoManager {
    registry_dir: PathBuf,
    cwd: PathBuf,
    open: Mutex<HashMap<String, OpenRepo>>,
    reopens: AtomicU64,
}

fn dev_ino(path: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path)
        .with_context(|| format!("stat em '{}'", path.display()))?;
    Ok((meta.dev(), meta.ino()))
}

/// Igualdade de paths tolerante: canonicaliza os dois lados quando possível.
fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a == b,
    }
}

impl RepoManager {
    pub fn new(registry_dir: PathBuf, cwd: PathBuf) -> Self {
        RepoManager {
            registry_dir,
            cwd,
            open: Mutex::new(HashMap::new()),
            reopens: AtomicU64::new(0),
        }
    }

    /// Quantos reopens por swap detectado já aconteceram (observabilidade).
    pub fn reopen_count(&self) -> u64 {
        self.reopens.load(Ordering::Relaxed)
    }

    /// Entradas do registry global (para `list_repos`/resources) — registry
    /// ausente é `[]`, nunca erro.
    pub fn registry_entries(&self) -> Result<Vec<RegistryEntry>> {
        cartoengram_store::list_repos(&self.registry_dir).context("lendo registry global")
    }

    /// Resolve `repo` (nome ou path) contra o registry; omitido → único
    /// indexado, ou o repo cujo path é ancestral do cwd do servidor.
    pub fn resolve(&self, repo: Option<&str>) -> Result<RepoRef> {
        let entries = cartoengram_store::list_repos(&self.registry_dir)
            .context("lendo registry global")?;
        if entries.is_empty() {
            anyhow::bail!(
                "nenhum repositório indexado — rode `cartoengram analyze` num repositório"
            );
        }
        let names = || {
            entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };

        let entry = match repo {
            Some(wanted) => entries
                .iter()
                .find(|e| e.name == wanted)
                .or_else(|| {
                    entries
                        .iter()
                        .find(|e| same_path(Path::new(&e.path), Path::new(wanted)))
                })
                .with_context(|| {
                    format!(
                        "repo '{wanted}' não está no registry — indexados: {}",
                        names()
                    )
                })?,
            None if entries.len() == 1 => &entries[0],
            None => {
                // cwd (ou ancestral) dentro de um repo indexado desambigua;
                // o path mais específico (mais longo) vence.
                let cwd = self.cwd.canonicalize().unwrap_or_else(|_| self.cwd.clone());
                entries
                    .iter()
                    .filter(|e| {
                        let root = Path::new(&e.path);
                        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
                        cwd.starts_with(root)
                    })
                    .max_by_key(|e| e.path.len())
                    .with_context(|| {
                        format!(
                            "vários repos indexados — use o parâmetro `repo`: {}",
                            names()
                        )
                    })?
            }
        };

        self.open_entry(entry)
    }

    fn open_entry(&self, entry: &RegistryEntry) -> Result<RepoRef> {
        let repo_root = PathBuf::from(&entry.path);
        let index_dir = repo_root.join(".cartoengram");
        let db_path = index_dir.join("lbug");
        let (dev, ino) = dev_ino(&db_path).with_context(|| {
            format!(
                "índice de '{}' ausente em '{}' — rode `cartoengram analyze` no repositório",
                entry.name,
                index_dir.display()
            )
        })?;

        let mut open = self.open.lock().expect("mutex do cache de repos");
        let cached = open.get(&entry.name);
        let handle = match cached {
            Some(o) if (o.dev, o.ino) == (dev, ino) => Arc::clone(&o.handle),
            stale => {
                if stale.is_some() {
                    self.reopens.fetch_add(1, Ordering::Relaxed);
                }
                let handle = Arc::new(ReadHandle::open(&index_dir)?);
                open.insert(
                    entry.name.clone(),
                    OpenRepo {
                        handle: Arc::clone(&handle),
                        dev,
                        ino,
                    },
                );
                handle
            }
        };
        drop(open);

        // Meta fresca: cartoengram.json local vence; registry é fallback.
        let meta = std::fs::read_to_string(index_dir.join("cartoengram.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<IndexMeta>(&raw).ok())
            .unwrap_or_else(|| entry.clone());

        Ok(RepoRef {
            name: entry.name.clone(),
            repo_root,
            index_dir,
            meta,
            handle,
        })
    }
}

/// Executa uma query do lbug (sync) fora do executor async.
pub async fn run_query(handle: Arc<ReadHandle>, cypher: String) -> Result<QueryRows> {
    tokio::task::spawn_blocking(move || handle.query(&cypher))
        .await
        .context("join do spawn_blocking")?
}
