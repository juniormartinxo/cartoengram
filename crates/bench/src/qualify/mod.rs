//! `cartoengram-bench corpus`: executa o corpus de qualificação
//! (`corpus/`) contra o indexador e o banco reais e publica a linha de
//! base — relações exatas, diferenças de granularidade, ausentes e
//! indevidas, precisão/recall por linguagem e construção, e a relevância
//! da busca. O GitNexus entra como comparador opcional, nunca como
//! gabarito.
//!
//! O modo `--check` é a catraca: falha se aparecer divergência fora de
//! `corpus/baseline/known-failures.toml` ou se uma falha conhecida sumir
//! sem o registro ser atualizado. Nenhum dos dois caminhos regenera as
//! expectativas a partir da implementação.

pub mod compare;
pub mod model;
pub mod report;
pub mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::{Deserialize, Serialize};

use compare::{Outcome, compare, granular_match};
use model::{Case, CaseKind, Corpus, Relation, Support, node_file, sample_category};
use tools::{Cartoengram, Gitnexus, Hit};

#[derive(Debug, Args)]
pub struct CorpusArgs {
    /// Raiz do corpus.
    #[arg(long, default_value = "corpus")]
    pub corpus_dir: PathBuf,

    /// Onde gravar `report.json` e `report.md` (default: <corpus>/baseline).
    #[arg(long)]
    pub out_dir: Option<PathBuf>,

    /// Caminho/nome do binário cartoengram.
    #[arg(long, default_value = "cartoengram")]
    pub cartoengram_bin: String,

    /// Caminho/nome do binário gitnexus (comparador).
    #[arg(long, default_value = "gitnexus")]
    pub gitnexus_bin: String,

    /// Não roda o comparador GitNexus (a coluna sai como ausente).
    #[arg(long)]
    pub no_gitnexus: bool,

    /// Só valida a estrutura do corpus, sem executar nada.
    #[arg(long)]
    pub validate_only: bool,

    /// Catraca: falha se as divergências diferirem de known-failures.toml.
    #[arg(long)]
    pub check: bool,

    /// Grava as divergências atuais como known-failures.toml. Use só ao
    /// congelar a linha de base; nunca para fazer um caso "passar".
    #[arg(long)]
    pub write_known_failures: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct KnownFailures {
    pub divergences: Vec<String>,
}

pub fn run(args: &CorpusArgs) -> Result<()> {
    let corpus = Corpus::load(&args.corpus_dir)?;
    corpus.validate()?;
    eprintln!(
        "corpus válido: {} casos, {} amostras reais, {} conjuntos de busca",
        corpus.cases.len(),
        corpus.samples.len(),
        corpus.query_sets.len()
    );
    if args.validate_only {
        return Ok(());
    }

    let carto = Cartoengram {
        bin: &args.cartoengram_bin,
    };
    let gn = Gitnexus {
        bin: &args.gitnexus_bin,
    };
    let use_gn = !args.no_gitnexus && gn.available();
    if !args.no_gitnexus && !use_gn {
        eprintln!("aviso: gitnexus indisponível — coluna do comparador sai como ausente");
    }

    let work = tempfile::tempdir().context("criando diretório de trabalho")?;
    let report = execute(&corpus, &carto, use_gn.then_some(&gn), work.path())?;

    let out_dir = args
        .out_dir
        .clone()
        .unwrap_or_else(|| corpus.root.join("baseline"));
    std::fs::create_dir_all(&out_dir)?;
    std::fs::write(
        out_dir.join("report.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    std::fs::write(out_dir.join("report.md"), report::render_markdown(&report))?;
    eprintln!(
        "relatório gravado em {} ({} divergências)",
        out_dir.display(),
        report.divergences.len()
    );

    let known_path = corpus.root.join("baseline/known-failures.toml");
    if args.write_known_failures {
        let known = KnownFailures {
            divergences: report.divergences.clone(),
        };
        std::fs::write(&known_path, render_known_failures(&known))?;
        eprintln!("known-failures gravado em {}", known_path.display());
    }
    if args.check {
        let known: KnownFailures = toml::from_str(
            &std::fs::read_to_string(&known_path)
                .with_context(|| format!("lendo {}", known_path.display()))?,
        )?;
        ratchet(&known, &report.divergences)?;
        eprintln!("catraca ok: divergências idênticas às conhecidas");
    }
    Ok(())
}

fn render_known_failures(k: &KnownFailures) -> String {
    let mut s = String::from(
        "# Divergências conhecidas da linha de base do corpus.\n\
         # Cada linha é uma falha real, não uma aprovação: a catraca\n\
         # (`cartoengram-bench corpus --check`) falha se surgir divergência\n\
         # nova ou se uma destas sumir sem atualizar este arquivo.\n\
         # Nunca edite uma expectativa para remover uma linha daqui.\n\
         divergences = [\n",
    );
    for d in &k.divergences {
        s.push_str(&format!("  {},\n", toml_string(d)));
    }
    s.push_str("]\n");
    s
}

fn toml_string(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

pub fn ratchet(known: &KnownFailures, current: &[String]) -> Result<()> {
    let known: BTreeSet<&str> = known.divergences.iter().map(String::as_str).collect();
    let current: BTreeSet<&str> = current.iter().map(String::as_str).collect();
    let new: Vec<&str> = current.difference(&known).copied().collect();
    let gone: Vec<&str> = known.difference(&current).copied().collect();
    if new.is_empty() && gone.is_empty() {
        return Ok(());
    }
    let mut msg = String::from("catraca do corpus falhou");
    if !new.is_empty() {
        msg.push_str(&format!("\n divergências novas ({}):", new.len()));
        for d in &new {
            msg.push_str(&format!("\n  + {d}"));
        }
    }
    if !gone.is_empty() {
        msg.push_str(&format!(
            "\n falhas conhecidas que não ocorrem mais ({}) — confirme e atualize known-failures.toml:",
            gone.len()
        ));
        for d in &gone {
            msg.push_str(&format!("\n  - {d}"));
        }
    }
    bail!(msg)
}

// ---------------------------------------------------------------------
// Relatório (dados)
// ---------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct Report {
    pub date: String,
    pub cartoengram_version: String,
    pub gitnexus_version: Option<String>,
    pub corpus_commit: String,
    pub repos: Vec<RepoInfo>,
    pub cases: Vec<CaseReport>,
    pub samples: Vec<SampleReport>,
    pub metrics: Metrics,
    pub search: Vec<SearchSetReport>,
    pub divergences: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct RepoInfo {
    pub name: String,
    pub commit: String,
    pub source: String,
    /// `ok` ou a falha do `analyze` — uma falha não aborta o relatório:
    /// vira divergência e as amostras/consultas do repo ficam `not-run`.
    pub analysis: String,
    pub gitnexus: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CaseReport {
    pub id: String,
    pub language: String,
    pub construct: String,
    pub support: Support,
    pub kind: CaseKind,
    pub relations: Vec<String>,
    pub expected: usize,
    pub outcome: Outcome,
    /// Sinal de limitação por consulta: ainda não existe no produto
    /// (chega com #9). `None` quando o caso não declara limitação.
    pub limitation_signal: Option<String>,
    pub gitnexus: Option<Outcome>,
}

#[derive(Debug, Serialize)]
pub struct SampleReport {
    pub id: String,
    pub repo: String,
    pub language: String,
    pub construct: String,
    pub category: Option<String>,
    pub relation: Relation,
    /// `exact`, `granularity` ou `missing`.
    pub status: String,
    pub observed: Option<Relation>,
    pub forbidden_hits: Vec<Relation>,
    pub gitnexus: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Tally {
    pub expected: usize,
    pub exact: usize,
    pub granularity: usize,
    pub missing: usize,
    /// Só casos sintéticos (mundo fechado).
    pub unexpected: usize,
    /// Amostras cujo repositório não pôde ser analisado: fora do
    /// denominador, e nunca contadas como aprovadas.
    pub not_run: usize,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
}

impl Tally {
    fn finish(&mut self, closed_world: bool) {
        self.recall = (self.expected > 0).then(|| self.exact as f64 / self.expected as f64);
        let observed = self.exact + self.granularity + self.unexpected;
        self.precision =
            (closed_world && observed > 0).then(|| self.exact as f64 / observed as f64);
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    /// Casos sintéticos positivos por linguagem.
    pub cases_by_language: BTreeMap<String, Tally>,
    /// Casos sintéticos positivos por (linguagem, construção).
    pub cases_by_construct: BTreeMap<String, Tally>,
    /// Relações fabricadas em casos negativos/inconclusivos, por linguagem.
    pub fabricated_by_language: BTreeMap<String, usize>,
    /// Amostras reais por linguagem (só recall: mundo aberto).
    pub samples_by_language: BTreeMap<String, Tally>,
    /// (linguagem, construção) declaradas sem nenhum caso nem amostra.
    pub without_sample: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct QueryReport {
    pub id: String,
    pub text: String,
    pub top: Vec<String>,
    /// Posição (1-based) do primeiro resultado relevante no top-k.
    pub first_relevant: Option<usize>,
    pub gitnexus_top: Option<Vec<String>>,
    pub gitnexus_first_relevant: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct SearchSetReport {
    pub set: String,
    pub repo: String,
    pub mode: String,
    pub observed_note: Option<String>,
    pub top_k: usize,
    pub conceptual: bool,
    pub origin: String,
    pub hits: usize,
    pub total: usize,
    pub queries: Vec<QueryReport>,
}

// ---------------------------------------------------------------------
// Execução
// ---------------------------------------------------------------------

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

fn expand_path(raw: &str, base: &Path) -> PathBuf {
    let p = if let Some(rest) = raw.strip_prefix("~/") {
        PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
    } else {
        PathBuf::from(raw)
    };
    if p.is_absolute() { p } else { base.join(p) }
}

/// Extrai `commit` de `repo` para `dst` via `git archive` — leitura pura
/// do repositório de origem, sem worktree nem checkout.
fn materialize(repo: &Path, commit: &str, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    let status = Command::new("sh")
        .arg("-c")
        .arg(r#"git -C "$1" archive --format=tar "$2" | tar -x -C "$3""#)
        .arg("sh")
        .arg(repo)
        .arg(commit)
        .arg(dst)
        .status()
        .context("executando git archive")?;
    if !status.success() {
        bail!(
            "git archive {commit} de {} falhou — o commit fixado existe nesse checkout?",
            repo.display()
        );
    }
    Ok(())
}

fn git_head(dir: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "desconhecido".to_string())
}

fn date_string() -> String {
    Command::new("date")
        .arg("+%F")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "data-desconhecida".to_string())
}

/// Restringe as arestas ao escopo julgado de um caso.
fn in_scope(case: &Case, rels: &[Relation]) -> Vec<Relation> {
    rels.iter()
        .filter(|r| case.relations.contains(&r.rel))
        .cloned()
        .collect()
}

fn rel_key(r: &Relation) -> String {
    format!("{} {} -> {}", r.rel, r.from, r.to)
}

fn execute(
    corpus: &Corpus,
    carto: &Cartoengram,
    gn: Option<&Gitnexus>,
    work: &Path,
) -> Result<Report> {
    let mut divergences = Vec::new();

    // --- casos sintéticos ---
    let mut cases = Vec::new();
    for (i, case) in corpus.cases.iter().enumerate() {
        eprintln!("caso {} ...", case.id);
        let dir = work.join(format!("case-{i}"));
        let repo = dir.join(&case.id);
        copy_dir(&case.dir.join("src"), &repo)?;

        let home = dir.join("carto-home");
        let tag = format!("case/{}", case.id);
        let actual = match carto
            .analyze(&home, &repo)
            .and_then(|_| carto.relations(&home, &repo))
        {
            Ok(rels) => in_scope(case, &rels),
            Err(e) => {
                eprintln!("  falha: {e:#}");
                divergences.push(format!("{tag}/analyze-failed"));
                Vec::new()
            }
        };
        let expected: Vec<Relation> = case.expect.iter().map(|e| e.relation()).collect();
        let forbidden: Vec<Relation> = case.forbid.iter().map(|e| e.relation()).collect();
        let outcome = compare(&expected, &forbidden, &actual, true);

        let gitnexus = match gn {
            Some(gn) => {
                let gn_repo = dir.join(format!("gn-{}", case.id));
                copy_dir(&case.dir.join("src"), &gn_repo)?;
                let gn_home = dir.join("gn-home");
                match gn
                    .analyze(&gn_home, &gn_repo)
                    .and_then(|_| gn.relations(&gn_home, &gn_repo))
                {
                    Ok(rels) => Some(compare(&expected, &forbidden, &in_scope(case, &rels), true)),
                    Err(e) => {
                        eprintln!("  aviso: comparador falhou em {}: {e:#}", case.id);
                        None
                    }
                }
            }
            None => None,
        };

        for r in &outcome.missing {
            divergences.push(format!("{tag}/missing/{}", rel_key(r)));
        }
        for (e, _) in &outcome.granularity {
            divergences.push(format!("{tag}/granularity/{}", rel_key(e)));
        }
        for r in &outcome.unexpected {
            divergences.push(format!("{tag}/unexpected/{}", rel_key(r)));
        }
        let limitation_signal = case.limitation.as_ref().map(|_| {
            divergences.push(format!("{tag}/limitation-signal"));
            "indisponível: o produto ainda não indica limitação por consulta (#9)".to_string()
        });

        cases.push(CaseReport {
            id: case.id.clone(),
            language: case.language.clone(),
            construct: case.construct.clone(),
            support: corpus
                .support(&case.construct, &case.language)
                .expect("validado"),
            kind: case.kind,
            relations: case.relations.clone(),
            expected: expected.len(),
            outcome,
            limitation_signal,
            gitnexus,
        });
    }

    // --- repositórios reais ---
    let base = corpus.root.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut repo_infos = Vec::new();
    let mut real_rels: BTreeMap<String, Vec<Relation>> = BTreeMap::new();
    let mut real_dirs: BTreeMap<String, (PathBuf, PathBuf)> = BTreeMap::new();
    let mut gn_real_dirs: BTreeMap<String, (PathBuf, PathBuf)> = BTreeMap::new();
    for r in &corpus.repos {
        let src = std::env::var_os(&r.path_env)
            .map(PathBuf::from)
            .unwrap_or_else(|| expand_path(&r.default_path, &base));
        eprintln!("repo real {} @ {} ...", r.name, &r.commit[..12]);
        let repo = work.join(format!("real-{}", r.name)).join(&r.name);
        materialize(&src, &r.commit, &repo)?;
        let home = work.join(format!("real-{}", r.name)).join("carto-home");
        let analysis = match carto
            .analyze(&home, &repo)
            .and_then(|_| carto.relations(&home, &repo))
        {
            Ok(rels) => {
                real_rels.insert(r.name.clone(), rels);
                real_dirs.insert(r.name.clone(), (home, repo));
                "ok".to_string()
            }
            Err(e) => {
                eprintln!("  falha: {e:#}");
                divergences.push(format!("repo/{}/analyze-failed", r.name));
                format!("falhou: {e:#}")
            }
        };
        let gitnexus = gn.map(|gn| {
            let gn_repo = work.join(format!("gn-real-{}", r.name)).join(&r.name);
            let gn_home = work.join(format!("gn-real-{}", r.name)).join("gn-home");
            let result =
                materialize(&src, &r.commit, &gn_repo).and_then(|_| gn.analyze(&gn_home, &gn_repo));
            match result {
                Ok(()) => {
                    gn_real_dirs.insert(r.name.clone(), (gn_home, gn_repo));
                    "ok".to_string()
                }
                Err(e) => {
                    eprintln!("  aviso: comparador falhou em {}: {e:#}", r.name);
                    format!("falhou: {e:#}")
                }
            }
        });
        repo_infos.push(RepoInfo {
            name: r.name.clone(),
            commit: r.commit.clone(),
            source: src.display().to_string(),
            analysis,
            gitnexus,
        });
    }

    let mut samples = Vec::new();
    for s in &corpus.samples {
        let expected = s.relation();
        let gitnexus = gn_real_dirs.get(&s.repo).map(|(gn_home, gn_repo)| {
            let gn = gn.expect("dirs só existem com gn");
            match gn.relations_from(gn_home, gn_repo, &s.rel, &s.from) {
                Ok(gn_actual) => {
                    let o = compare(std::slice::from_ref(&expected), &[], &gn_actual, false);
                    sample_status(&o).0.to_string()
                }
                Err(e) => format!("falhou: {e:#}"),
            }
        });
        let Some(actual) = real_rels.get(&s.repo) else {
            divergences.push(format!("sample/{}/not-run", s.id));
            samples.push(SampleReport {
                id: s.id.clone(),
                repo: s.repo.clone(),
                language: s.language.clone(),
                construct: s.construct.clone(),
                category: sample_category(s).map(str::to_string),
                relation: expected,
                status: "not-run".to_string(),
                observed: None,
                forbidden_hits: Vec::new(),
                gitnexus,
            });
            continue;
        };
        let forbidden: Vec<Relation> = s.forbid.iter().map(|e| e.relation()).collect();
        let outcome = compare(std::slice::from_ref(&expected), &forbidden, actual, false);
        let (status, observed) = sample_status(&outcome);
        let tag = format!("sample/{}", s.id);
        if status != "exact" {
            divergences.push(format!("{tag}/{status}/{}", rel_key(&expected)));
        }
        for f in &outcome.forbidden_hits {
            divergences.push(format!("{tag}/forbidden/{}", rel_key(f)));
        }
        samples.push(SampleReport {
            id: s.id.clone(),
            repo: s.repo.clone(),
            language: s.language.clone(),
            construct: s.construct.clone(),
            category: sample_category(s).map(str::to_string),
            relation: expected,
            status: status.to_string(),
            observed,
            forbidden_hits: outcome.forbidden_hits,
            gitnexus,
        });
    }

    // --- busca ---
    let mut search = Vec::new();
    for set in &corpus.query_sets {
        let mut queries = Vec::new();
        let mut observed_note = None;
        let gn_search = |q: &model::Query| match gn_real_dirs.get(&set.repo) {
            Some((gn_home, gn_repo)) => {
                match gn
                    .expect("dirs só existem com gn")
                    .search(gn_home, gn_repo, &q.text)
                {
                    Ok(gh) => (
                        Some(gh.iter().take(set.top_k).map(hit_label).collect()),
                        first_relevant(&gh, &q.relevant, set.top_k),
                    ),
                    Err(e) => {
                        eprintln!("aviso: busca do gitnexus falhou em {}: {e:#}", q.id);
                        (None, None)
                    }
                }
            }
            None => (None, None),
        };
        let Some((home, repo)) = real_dirs.get(&set.repo) else {
            for q in &set.query {
                divergences.push(format!("search/{}/{}/not-run", set.set, q.id));
                let (gitnexus_top, gitnexus_first_relevant) = gn_search(q);
                queries.push(QueryReport {
                    id: q.id.clone(),
                    text: q.text.clone(),
                    top: Vec::new(),
                    first_relevant: None,
                    gitnexus_top,
                    gitnexus_first_relevant,
                });
            }
            search.push(SearchSetReport {
                set: set.set.clone(),
                repo: set.repo.clone(),
                mode: set.mode.clone(),
                observed_note: Some(format!("não executado: análise de {} falhou", set.repo)),
                top_k: set.top_k,
                conceptual: set.conceptual,
                origin: set.origin.clone(),
                hits: 0,
                total: queries.len(),
                queries,
            });
            continue;
        };
        for q in &set.query {
            let (hits, note) = carto.search(home, repo, &q.text, set.top_k)?;
            observed_note = observed_note.or(note);
            let first = first_relevant(&hits, &q.relevant, set.top_k);
            if first.is_none() {
                divergences.push(format!("search/{}/{}/miss", set.set, q.id));
            }
            let (gitnexus_top, gitnexus_first_relevant) = gn_search(q);
            queries.push(QueryReport {
                id: q.id.clone(),
                text: q.text.clone(),
                top: hits.iter().take(set.top_k).map(hit_label).collect(),
                first_relevant: first,
                gitnexus_top,
                gitnexus_first_relevant,
            });
        }
        if set.mode == "lexical"
            && !observed_note
                .as_deref()
                .is_some_and(|n| n.starts_with("BM25-only"))
        {
            divergences.push(format!("search/{}/mode-not-lexical", set.set));
        }
        let hits = queries
            .iter()
            .filter(|q| q.first_relevant.is_some())
            .count();
        search.push(SearchSetReport {
            set: set.set.clone(),
            repo: set.repo.clone(),
            mode: set.mode.clone(),
            observed_note,
            top_k: set.top_k,
            conceptual: set.conceptual,
            origin: set.origin.clone(),
            hits,
            total: queries.len(),
            queries,
        });
    }

    let metrics = metrics(corpus, &cases, &samples);
    divergences.sort();
    divergences.dedup();

    Ok(Report {
        date: date_string(),
        cartoengram_version: carto.version(),
        gitnexus_version: gn.map(|g| g.version()),
        corpus_commit: git_head(&corpus.root),
        repos: repo_infos,
        cases,
        samples,
        metrics,
        search,
        divergences,
    })
}

fn sample_status(o: &Outcome) -> (&'static str, Option<Relation>) {
    if let Some(e) = o.exact.first() {
        ("exact", Some(e.clone()))
    } else if let Some((_, a)) = o.granularity.first() {
        ("granularity", Some(a.clone()))
    } else {
        ("missing", None)
    }
}

fn hit_label(h: &Hit) -> String {
    format!("{} {} ({})", h.kind, h.name, h.file)
}

/// Um resultado é relevante se casa algum item do conjunto: por nome no
/// arquivo indicado, ou — quando o item só dá o arquivo — o próprio
/// arquivo ou qualquer símbolo nele.
pub fn is_relevant(hit: &Hit, relevant: &[model::Relevant]) -> bool {
    relevant.iter().any(|r| {
        hit.file == r.file
            && match &r.symbol {
                Some(name) => hit.name == *name,
                None => true,
            }
    })
}

fn first_relevant(hits: &[Hit], relevant: &[model::Relevant], top_k: usize) -> Option<usize> {
    hits.iter()
        .take(top_k)
        .position(|h| is_relevant(h, relevant))
        .map(|p| p + 1)
}

fn metrics(corpus: &Corpus, cases: &[CaseReport], samples: &[SampleReport]) -> Metrics {
    let mut m = Metrics::default();
    for (spec, c) in corpus.cases.iter().zip(cases) {
        match c.kind {
            CaseKind::Positive => {
                let o = &c.outcome;
                let lang = m.cases_by_language.entry(c.language.clone()).or_default();
                lang.expected += c.expected;
                lang.exact += o.exact.len();
                lang.granularity += o.granularity.len();
                lang.missing += o.missing.len();
                lang.unexpected += o.unexpected.len();

                // por construção: cada expectativa conta na sua; as
                // indevidas, sem expectativa de origem, na do caso.
                for e in &spec.expect {
                    let construct = e.construct.as_deref().unwrap_or(&spec.construct);
                    let t = m
                        .cases_by_construct
                        .entry(format!("{} / {construct}", c.language))
                        .or_default();
                    let r = e.relation();
                    t.expected += 1;
                    if o.exact.contains(&r) {
                        t.exact += 1;
                    } else if o.granularity.iter().any(|(x, _)| *x == r) {
                        t.granularity += 1;
                    } else {
                        t.missing += 1;
                    }
                }
                m.cases_by_construct
                    .entry(format!("{} / {}", c.language, c.construct))
                    .or_default()
                    .unexpected += o.unexpected.len();
            }
            CaseKind::Negative | CaseKind::Inconclusive => {
                *m.fabricated_by_language
                    .entry(c.language.clone())
                    .or_default() += c.outcome.unexpected.len();
            }
        }
    }
    for t in m
        .cases_by_language
        .values_mut()
        .chain(m.cases_by_construct.values_mut())
    {
        t.finish(true);
    }
    for s in samples {
        let t = m.samples_by_language.entry(s.language.clone()).or_default();
        if s.status == "not-run" {
            t.not_run += 1;
            continue;
        }
        t.expected += 1;
        match s.status.as_str() {
            "exact" => t.exact += 1,
            "granularity" => t.granularity += 1,
            _ => t.missing += 1,
        }
    }
    for t in m.samples_by_language.values_mut() {
        t.finish(false);
    }

    let covered: BTreeSet<(String, String)> = corpus
        .cases
        .iter()
        .flat_map(|c| {
            std::iter::once((c.language.clone(), c.construct.clone())).chain(
                c.expect
                    .iter()
                    .chain(&c.forbid)
                    .filter_map(|e| e.construct.clone().map(|k| (c.language.clone(), k))),
            )
        })
        .chain(
            corpus
                .samples
                .iter()
                .map(|s| (s.language.clone(), s.construct.clone())),
        )
        .collect();
    for c in &corpus.constructs {
        for (lang, support) in &c.support {
            if *support != Support::Unsupported && !covered.contains(&(lang.clone(), c.id.clone()))
            {
                m.without_sample.push(format!("{lang} / {}", c.id));
            }
        }
    }
    m.without_sample.sort();
    m
}

/// Usado pelo relatório: a relação observada que pareou por granularidade.
pub fn describe_granularity(expected: &Relation, actual: &Relation) -> String {
    debug_assert!(granular_match(expected, actual));
    let side = |e: &str, a: &str| {
        if e == a {
            None
        } else {
            Some(format!("{e} ≈ {a}"))
        }
    };
    [
        side(&expected.from, &actual.from),
        side(&expected.to, &actual.to),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("; ")
}

/// Arquivo de um id, para o relatório agrupar.
pub fn file_of(id: &str) -> &str {
    node_file(id).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratchet_reports_new_and_vanished() {
        let known = KnownFailures {
            divergences: vec!["a".into(), "b".into()],
        };
        assert!(ratchet(&known, &["a".into(), "b".into()]).is_ok());
        let err = ratchet(&known, &["a".into(), "c".into()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("+ c") && err.contains("- b"));
    }

    #[test]
    fn relevance_by_symbol_or_file() {
        let hit = Hit {
            name: "mergeWithRRF".into(),
            file: "src/search/hybrid.ts".into(),
            kind: "Function".into(),
        };
        let by_symbol = [model::Relevant {
            file: "src/search/hybrid.ts".into(),
            symbol: Some("mergeWithRRF".into()),
        }];
        let by_file = [model::Relevant {
            file: "src/search/hybrid.ts".into(),
            symbol: None,
        }];
        let other = [model::Relevant {
            file: "src/search/hybrid.ts".into(),
            symbol: Some("other".into()),
        }];
        assert!(is_relevant(&hit, &by_symbol));
        assert!(is_relevant(&hit, &by_file));
        assert!(!is_relevant(&hit, &other));
    }

    #[test]
    fn known_failures_round_trip() {
        let k = KnownFailures {
            divergences: vec!["case/x/missing/CALLS \"a\" -> b".into()],
        };
        let back: KnownFailures = toml::from_str(&render_known_failures(&k)).unwrap();
        assert_eq!(back.divergences, k.divergences);
    }
}
