//! Execução do corpus contra o indexador e o banco reais.
//!
//! Nenhuma falha de ferramenta aborta o relatório: `analyze` que quebra,
//! commit fixado que não pode ser extraído ou consulta que falha viram
//! divergência, e o que dependia deles fica marcado como não executado —
//! nunca como aprovado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::compare::compare;
use super::metrics::metrics;
use super::model::{Case, Corpus, Query, QuerySet, Relation, Relevant, SearchMode};
use super::report::{
    CaseReport, QueryReport, RepoInfo, Report, SampleReport, SampleStatus, Scope, SearchSetReport,
    hit_label,
};
use super::tools::{Cartoengram, Gitnexus, Hit};

/// Diretórios (`home`, `repo`) de um índice pronto.
type Indexed = (PathBuf, PathBuf);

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
    let status = Command::new("bash")
        .args(["-o", "pipefail", "-c"])
        .arg(r#"git -C "$1" archive --format=tar "$2" | tar -x -C "$3""#)
        .arg("bash")
        .arg(repo)
        .arg(commit)
        .arg(dst)
        .status()
        .context("executando git archive")?;
    if !status.success() {
        bail!(
            "git archive {commit} de {} falhou — o checkout existe e tem o commit fixado?",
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

/// Restringe as arestas aos tipos de relação julgados no caso. A fixture
/// é a raiz analisada, então todo nó observado já pertence a ela.
fn in_scope(case: &Case, rels: &[Relation]) -> Vec<Relation> {
    rels.iter()
        .filter(|r| case.relations.contains(&r.rel))
        .cloned()
        .collect()
}

fn rel_key(r: &Relation) -> String {
    format!("{} {} -> {}", r.rel, r.from, r.to)
}

/// Um resultado é relevante se casa algum item do conjunto: por nome no
/// arquivo indicado, ou — quando o item só dá o arquivo — o próprio
/// arquivo ou qualquer símbolo nele.
pub fn is_relevant(hit: &Hit, relevant: &[Relevant]) -> bool {
    relevant.iter().any(|r| {
        hit.file == r.file
            && match &r.symbol {
                Some(name) => hit.name == *name,
                None => true,
            }
    })
}

fn first_relevant(hits: &[Hit], relevant: &[Relevant], top_k: usize) -> Option<usize> {
    hits.iter()
        .take(top_k)
        .position(|h| is_relevant(h, relevant))
        .map(|p| p + 1)
}

pub struct Runner<'a> {
    pub corpus: &'a Corpus,
    pub carto: &'a Cartoengram<'a>,
    pub gn: Option<&'a Gitnexus<'a>>,
    pub work: &'a Path,
    pub scope: Scope,
}

struct Real {
    infos: Vec<RepoInfo>,
    rels: BTreeMap<String, Vec<Relation>>,
    carto: BTreeMap<String, Indexed>,
    gn: BTreeMap<String, Indexed>,
}

impl Runner<'_> {
    pub fn execute(&self) -> Result<Report> {
        let mut divergences = Vec::new();
        let cases = self.cases(&mut divergences)?;
        let (repos, samples, search) = match self.scope {
            Scope::Synthetic => (Vec::new(), Vec::new(), Vec::new()),
            Scope::All => {
                let real = self.real_repos(&mut divergences);
                let samples = self.samples(&real, &mut divergences);
                let search = self.search(&real, &mut divergences);
                (real.infos, samples, search)
            }
        };
        let metrics = metrics(self.corpus, &cases, &samples);
        divergences.sort();
        divergences.dedup();
        Ok(Report {
            date: date_string(),
            scope: self.scope,
            cartoengram_version: self.carto.version(),
            gitnexus_version: self.gn.map(|g| g.version()),
            corpus_commit: git_head(&self.corpus.root),
            repos,
            cases,
            samples,
            metrics,
            search,
            divergences,
        })
    }

    fn cases(&self, divergences: &mut Vec<String>) -> Result<Vec<CaseReport>> {
        let mut out = Vec::new();
        for (i, case) in self.corpus.cases.iter().enumerate() {
            eprintln!("caso {} ...", case.id);
            let dir = self.work.join(format!("case-{i}"));
            let repo = dir.join(&case.id);
            copy_dir(&case.dir.join("src"), &repo)?;

            let home = dir.join("carto-home");
            let tag = format!("case/{}", case.id);
            let actual = match self
                .carto
                .analyze(&home, &repo)
                .and_then(|_| self.carto.relations(&home, &repo))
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

            let gitnexus = match self.gn {
                Some(gn) => {
                    let gn_repo = dir.join(format!("gn-{}", case.id));
                    let gn_home = dir.join("gn-home");
                    match copy_dir(&case.dir.join("src"), &gn_repo)
                        .and_then(|_| gn.analyze(&gn_home, &gn_repo))
                        .and_then(|_| gn.relations(&gn_home, &gn_repo))
                    {
                        Ok(rels) => {
                            Some(compare(&expected, &forbidden, &in_scope(case, &rels), true))
                        }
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
                "indisponível: o produto ainda não indica limitação por consulta (CRT-9)"
                    .to_string()
            });

            out.push(CaseReport {
                id: case.id.clone(),
                language: case.language.clone(),
                construct: case.construct.clone(),
                support: self
                    .corpus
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
        Ok(out)
    }

    fn real_repos(&self, divergences: &mut Vec<String>) -> Real {
        let base = self.corpus.root.parent().unwrap_or(Path::new("."));
        let mut real = Real {
            infos: Vec::new(),
            rels: BTreeMap::new(),
            carto: BTreeMap::new(),
            gn: BTreeMap::new(),
        };
        for r in &self.corpus.repos {
            let src = std::env::var_os(&r.path_env)
                .map(PathBuf::from)
                .unwrap_or_else(|| expand_path(&r.default_path, base));
            eprintln!("repo real {} @ {} ...", r.name, &r.commit[..12]);
            let dir = self.work.join(format!("real-{}", r.name));
            let (home, repo) = (dir.join("carto-home"), dir.join(&r.name));
            let analysis = match materialize(&src, &r.commit, &repo)
                .and_then(|_| self.carto.analyze(&home, &repo))
                .and_then(|_| self.carto.relations(&home, &repo))
            {
                Ok(rels) => {
                    real.rels.insert(r.name.clone(), rels);
                    real.carto.insert(r.name.clone(), (home, repo));
                    "ok".to_string()
                }
                Err(e) => {
                    eprintln!("  falha: {e:#}");
                    divergences.push(format!("repo/{}/analyze-failed", r.name));
                    format!("falhou: {e:#}")
                }
            };
            let gitnexus = self.gn.map(|gn| {
                let dir = self.work.join(format!("gn-real-{}", r.name));
                let (gn_home, gn_repo) = (dir.join("gn-home"), dir.join(&r.name));
                match materialize(&src, &r.commit, &gn_repo)
                    .and_then(|_| gn.analyze(&gn_home, &gn_repo))
                {
                    Ok(()) => {
                        real.gn.insert(r.name.clone(), (gn_home, gn_repo));
                        "ok".to_string()
                    }
                    Err(e) => {
                        eprintln!("  aviso: comparador falhou em {}: {e:#}", r.name);
                        format!("falhou: {e:#}")
                    }
                }
            });
            real.infos.push(RepoInfo {
                name: r.name.clone(),
                commit: r.commit.clone(),
                source: src.display().to_string(),
                analysis,
                gitnexus,
            });
        }
        real
    }

    fn samples(&self, real: &Real, divergences: &mut Vec<String>) -> Vec<SampleReport> {
        let mut out = Vec::new();
        for s in &self.corpus.samples {
            let expected = s.relation();
            let tag = format!("sample/{}", s.id);
            let gitnexus = real.gn.get(&s.repo).map(|(gn_home, gn_repo)| {
                let gn = self
                    .gn
                    .expect("índices do gitnexus só existem com o comparador");
                match gn.relations_from(gn_home, gn_repo, &s.rel, &s.from) {
                    Ok(gn_actual) => {
                        let o = compare(std::slice::from_ref(&expected), &[], &gn_actual, false);
                        SampleStatus::of(&o).0.key().to_string()
                    }
                    Err(e) => format!("falhou: {e:#}"),
                }
            });
            let Some(actual) = real.rels.get(&s.repo) else {
                divergences.push(format!("{tag}/not-run"));
                out.push(SampleReport::new(
                    s,
                    SampleStatus::NotRun,
                    None,
                    Vec::new(),
                    gitnexus,
                ));
                continue;
            };
            let forbidden: Vec<Relation> = s.forbid.iter().map(|e| e.relation()).collect();
            let outcome = compare(std::slice::from_ref(&expected), &forbidden, actual, false);
            let (status, observed) = SampleStatus::of(&outcome);
            if status != SampleStatus::Exact {
                divergences.push(format!("{tag}/{}/{}", status.key(), rel_key(&expected)));
            }
            for f in &outcome.forbidden_hits {
                divergences.push(format!("{tag}/forbidden/{}", rel_key(f)));
            }
            out.push(SampleReport::new(
                s,
                status,
                observed,
                outcome.forbidden_hits,
                gitnexus,
            ));
        }
        out
    }

    fn gn_search(&self, real: &Real, set: &QuerySet, q: &Query, report: &mut QueryReport) {
        let Some((gn_home, gn_repo)) = real.gn.get(&set.repo) else {
            return;
        };
        let gn = self
            .gn
            .expect("índices do gitnexus só existem com o comparador");
        match gn.search(gn_home, gn_repo, &q.text) {
            Ok(hits) => {
                report.gitnexus_top = Some(hits.iter().take(set.top_k).map(hit_label).collect());
                report.gitnexus_first_relevant = first_relevant(&hits, &q.relevant, set.top_k);
            }
            Err(e) => eprintln!("aviso: busca do gitnexus falhou em {}: {e:#}", q.id),
        }
    }

    fn search(&self, real: &Real, divergences: &mut Vec<String>) -> Vec<SearchSetReport> {
        let mut out = Vec::new();
        for set in &self.corpus.query_sets {
            let indexed = real.carto.get(&set.repo);
            let mut observed_note = None;
            let mut queries = Vec::new();
            for q in &set.query {
                let tag = format!("search/{}/{}", set.set, q.id);
                let mut report = match indexed {
                    None => {
                        divergences.push(format!("{tag}/not-run"));
                        QueryReport::failed(q, format!("análise de {} falhou", set.repo))
                    }
                    Some((home, repo)) => match self.carto.search(home, repo, &q.text, set.top_k) {
                        Ok((hits, note)) => {
                            observed_note = observed_note.or(note);
                            let first = first_relevant(&hits, &q.relevant, set.top_k);
                            if first.is_none() {
                                divergences.push(format!("{tag}/miss"));
                            }
                            let top = hits.iter().take(set.top_k).map(hit_label).collect();
                            QueryReport::new(q, top, first)
                        }
                        Err(e) => {
                            eprintln!("  falha na consulta {}: {e:#}", q.id);
                            divergences.push(format!("{tag}/failed"));
                            QueryReport::failed(q, format!("{e:#}"))
                        }
                    },
                };
                self.gn_search(real, set, q, &mut report);
                queries.push(report);
            }
            let executed = queries.iter().any(|q| q.error.is_none());
            if executed
                && set.mode == SearchMode::Lexical
                && !observed_note
                    .as_deref()
                    .is_some_and(|n| n.starts_with("BM25-only"))
            {
                divergences.push(format!("search/{}/mode-not-lexical", set.set));
            }
            out.push(SearchSetReport::new(set, observed_note, queries));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relevance_by_symbol_or_file() {
        let hit = Hit {
            name: "mergeWithRRF".into(),
            file: "src/search/hybrid.ts".into(),
            kind: "Function".into(),
        };
        let item = |symbol: Option<&str>| Relevant {
            file: "src/search/hybrid.ts".into(),
            symbol: symbol.map(str::to_string),
        };
        assert!(is_relevant(&hit, &[item(Some("mergeWithRRF"))]));
        assert!(is_relevant(&hit, &[item(None)]));
        assert!(!is_relevant(&hit, &[item(Some("other"))]));
    }

    #[test]
    fn materialize_extracts_a_commit() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let dst = tempfile::tempdir().unwrap();
        materialize(repo, "HEAD", dst.path()).unwrap();
        assert!(dst.path().join("Cargo.toml").is_file());
    }

    #[test]
    fn missing_checkout_is_an_error_not_a_panic() {
        let dst = tempfile::tempdir().unwrap();
        let err = materialize(
            Path::new("/nao/existe"),
            "0".repeat(40).as_str(),
            dst.path(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("/nao/existe"));
    }
}
