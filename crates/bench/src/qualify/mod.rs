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
pub mod execute;
pub mod metrics;
pub mod model;
pub mod report;
pub mod tools;

use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Args;
use serde::{Deserialize, Serialize};

use execute::Runner;
use model::Corpus;
use report::Scope;
use tools::{Cartoengram, Gitnexus};

#[derive(Debug, Args)]
pub struct CorpusArgs {
    /// Raiz do corpus.
    #[arg(long, default_value = "corpus")]
    pub corpus_dir: PathBuf,

    /// O que executar: só os casos sintéticos (autocontidos) ou também os
    /// repositórios reais e a busca, que exigem os checkouts fixados.
    #[arg(long, value_enum, default_value = "all")]
    pub scope: Scope,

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

    /// Catraca: falha se as divergências do escopo executado diferirem das
    /// de known-failures.toml.
    #[arg(long)]
    pub check: bool,

    /// Grava as divergências atuais como known-failures.toml (exige
    /// `--scope all`). Use só ao congelar a linha de base; nunca para
    /// fazer um caso "passar".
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
    if args.write_known_failures && args.scope != Scope::All {
        bail!("--write-known-failures exige --scope all: o registro cobre o corpus inteiro");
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
    let report = Runner {
        corpus: &corpus,
        carto: &carto,
        gn: use_gn.then_some(&gn),
        work: work.path(),
        scope: args.scope,
    }
    .execute()?;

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
        ratchet(&known, &report.divergences, args.scope)?;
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

/// Compara as divergências do escopo executado com as conhecidas do mesmo
/// escopo.
pub fn ratchet(known: &KnownFailures, current: &[String], scope: Scope) -> Result<()> {
    let known: BTreeSet<&str> = known
        .divergences
        .iter()
        .map(String::as_str)
        .filter(|d| scope.covers(d))
        .collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratchet_reports_new_and_vanished() {
        let known = KnownFailures {
            divergences: vec!["case/a".into(), "case/b".into()],
        };
        assert!(ratchet(&known, &["case/a".into(), "case/b".into()], Scope::All).is_ok());
        let err = ratchet(&known, &["case/a".into(), "case/c".into()], Scope::All)
            .unwrap_err()
            .to_string();
        assert!(err.contains("+ case/c") && err.contains("- case/b"));
    }

    #[test]
    fn synthetic_ratchet_ignores_real_repo_divergences() {
        let known = KnownFailures {
            divergences: vec!["case/a".into(), "sample/x/missing".into()],
        };
        assert!(ratchet(&known, &["case/a".into()], Scope::Synthetic).is_ok());
        assert!(ratchet(&known, &["case/a".into()], Scope::All).is_err());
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
