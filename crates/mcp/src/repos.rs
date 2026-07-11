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
    /// SP5: engine de busca híbrida do repo, construído sob demanda no
    /// primeiro `query` e derrubado junto com o handle no reopen-on-swap
    /// (o OpenRepo inteiro é substituído — invalidação de graça).
    engine: Option<Arc<cartoengram_search::HybridEngine>>,
    /// SP6: mapa uid→processes do repo, mesmo ciclo de vida do engine.
    process_map: Option<Arc<ProcessMap>>,
}

/// Metadados de um Process do índice (colunas do DDL SP2).
#[derive(Debug, Clone)]
pub struct ProcessMeta {
    pub id: String,
    /// `heuristicLabel` (o oráculo usa label==heuristicLabel).
    pub label: String,
    pub process_type: String,
    pub step_count: u64,
    pub entry_point_id: String,
    pub terminal_id: String,
    pub communities: Vec<String>,
}

/// Índice em memória dos processes de um repo: metadados + steps por uid de
/// símbolo — alimenta query.processes[], context.processes[] e os
/// affected_processes de impact/detect_changes (spec SP6 §6).
#[derive(Debug, Default)]
pub struct ProcessMap {
    pub processes: Vec<ProcessMeta>,
    /// uid do símbolo → [(índice em `processes`, step 1-indexed)].
    pub steps_by_uid: HashMap<String, Vec<(usize, u32)>>,
}

impl ProcessMap {
    /// Participações de um símbolo (vazio se não é step de nada).
    pub fn steps_of(&self, uid: &str) -> &[(usize, u32)] {
        self.steps_by_uid
            .get(uid)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

/// Carrega o mapa de processes do índice (2 queries; REGRA lbug: pattern
/// inline `{type: ...}`, nunca `r.type IN` em WHERE).
fn load_process_map(handle: &ReadHandle) -> Result<ProcessMap> {
    let rows = handle.query(
        "MATCH (p:Process) RETURN p.id, p.heuristicLabel, p.processType, p.stepCount, \
         p.entryPointId, p.terminalId, p.communities ORDER BY p.id",
    )?;
    let mut processes = Vec::with_capacity(rows.rows.len());
    let mut idx_by_id: HashMap<String, usize> = HashMap::new();
    for row in &rows.rows {
        let id = row[0].as_str().unwrap_or("").to_string();
        idx_by_id.insert(id.clone(), processes.len());
        processes.push(ProcessMeta {
            id,
            label: row[1].as_str().unwrap_or("").to_string(),
            process_type: row[2].as_str().unwrap_or("").to_string(),
            step_count: row[3].as_u64().unwrap_or(0),
            entry_point_id: row[4].as_str().unwrap_or("").to_string(),
            terminal_id: row[5].as_str().unwrap_or("").to_string(),
            communities: row[6]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    let mut steps_by_uid: HashMap<String, Vec<(usize, u32)>> = HashMap::new();
    if !processes.is_empty() {
        let rows = handle.query(
            "MATCH (s)-[r:CodeRelation {type: 'STEP_IN_PROCESS'}]->(p:Process) \
             RETURN s.id, p.id, r.step",
        )?;
        for row in &rows.rows {
            let uid = row[0].as_str().unwrap_or("").to_string();
            let Some(&idx) = idx_by_id.get(row[1].as_str().unwrap_or("")) else {
                continue;
            };
            let step = row[2].as_u64().unwrap_or(0) as u32;
            steps_by_uid.entry(uid).or_default().push((idx, step));
        }
        for v in steps_by_uid.values_mut() {
            v.sort();
        }
    }
    Ok(ProcessMap {
        processes,
        steps_by_uid,
    })
}

pub struct RepoManager {
    registry_dir: PathBuf,
    cwd: PathBuf,
    open: Mutex<HashMap<String, OpenRepo>>,
    reopens: AtomicU64,
    /// SP5: embedder GLOBAL lazy (modelo carregado uma vez por processo,
    /// compartilhado entre repos). `std::sync::Mutex` porque só é tocado
    /// dentro de `spawn_blocking`.
    embedder: Arc<Mutex<Option<cartoengram_search::Embedder>>>,
}

fn dev_ino(path: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).with_context(|| format!("stat em '{}'", path.display()))?;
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
            embedder: Arc::new(Mutex::new(None)),
        }
    }

    /// Engine de busca híbrida do repo, cacheado por geração de handle (o
    /// reopen-on-swap substitui o OpenRepo e o engine morre junto). A carga
    /// (leitura do índice inteiro) roda em `spawn_blocking`.
    pub async fn engine(&self, repo: &RepoRef) -> Result<Arc<cartoengram_search::HybridEngine>> {
        {
            let open = self.open.lock().expect("mutex do cache de repos");
            if let Some(o) = open.get(&repo.name) {
                // válido só se for a MESMA geração de handle (pós-swap difere)
                if Arc::ptr_eq(&o.handle, &repo.handle) {
                    if let Some(e) = &o.engine {
                        return Ok(Arc::clone(e));
                    }
                }
            }
        }
        let handle = Arc::clone(&repo.handle);
        let engine =
            tokio::task::spawn_blocking(move || cartoengram_search::HybridEngine::load(&handle))
                .await
                .context("join do spawn_blocking (engine)")??;
        let engine = Arc::new(engine);
        let mut open = self.open.lock().expect("mutex do cache de repos");
        if let Some(o) = open.get_mut(&repo.name) {
            if Arc::ptr_eq(&o.handle, &repo.handle) {
                o.engine = Some(Arc::clone(&engine));
            }
        }
        Ok(engine)
    }

    /// Mapa uid→processes do repo, cacheado por geração de handle — mesmo
    /// padrão do `engine()`: o reopen-on-swap substitui o OpenRepo e o mapa
    /// morre junto (invalidação de graça).
    pub async fn process_map(&self, repo: &RepoRef) -> Result<Arc<ProcessMap>> {
        {
            let open = self.open.lock().expect("mutex do cache de repos");
            if let Some(o) = open.get(&repo.name) {
                if Arc::ptr_eq(&o.handle, &repo.handle) {
                    if let Some(m) = &o.process_map {
                        return Ok(Arc::clone(m));
                    }
                }
            }
        }
        let handle = Arc::clone(&repo.handle);
        let map = tokio::task::spawn_blocking(move || load_process_map(&handle))
            .await
            .context("join do spawn_blocking (process_map)")??;
        let map = Arc::new(map);
        let mut open = self.open.lock().expect("mutex do cache de repos");
        if let Some(o) = open.get_mut(&repo.name) {
            if Arc::ptr_eq(&o.handle, &repo.handle) {
                o.process_map = Some(Arc::clone(&map));
            }
        }
        Ok(map)
    }

    /// Embeda a query com o modelo global lazy (1º uso carrega/baixa o modelo
    /// — latência documentada na descrição da tool).
    pub async fn embed_query(&self, text: String) -> Result<Vec<f32>> {
        let cell = Arc::clone(&self.embedder);
        tokio::task::spawn_blocking(move || {
            let mut guard = cell.lock().expect("mutex do embedder");
            if guard.is_none() {
                *guard = Some(cartoengram_search::Embedder::new(
                    &cartoengram_search::model_cache_dir(),
                )?);
            }
            guard.as_mut().unwrap().embed_query(&text)
        })
        .await
        .context("join do spawn_blocking (embed_query)")?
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
        let entries =
            cartoengram_store::list_repos(&self.registry_dir).context("lendo registry global")?;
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
                        engine: None,
                        process_map: None,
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
