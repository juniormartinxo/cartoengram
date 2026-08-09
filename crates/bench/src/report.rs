//! Formatação do relatório de benchmark: texto, JSON e markdown.
//!
//! Este módulo é só formatação — não faz spawn de processos nem lê disco
//! (exceto o que os testes criam). Consome os tipos já produzidos por
//! `runner` (medição de uma execução) e `extract` (contagens best-effort de
//! LOC/nós/arestas extraídas do stdout de cada ferramenta).

use std::fmt::Write as _;

use serde::Serialize;

use crate::extract::Counts;
use crate::runner::RunStatus;

/// A ressalva metodológica (design §3): o que a comparação mede e o que ela
/// NÃO mede, para que o número de tempo/RSS não seja lido como se os dois
/// lados fizessem o mesmo trabalho.
///
/// **Este texto tem data de validade e já venceu uma vez.** A redação
/// original (SP-Bench, 2026-07-08) afirmava que o cartoengram "não faz
/// nenhuma dessas coisas" — verdade em SP1+SP2, falso a partir do SP3. Ficou
/// no rodapé de todo relatório por um mês desqualificando o próprio resultado
/// na direção errada. Ao mudar o escopo do indexador, reveja este texto.
///
/// Presente nos 3 formatos de saída (texto, JSON, markdown), sempre.
pub const CAVEAT: &str = "RESSALVA METODOLÓGICA: os dois lados fazem hoje trabalho comparável no `analyze` sem `--embeddings` — resolução de imports/heranças, MRO, CALLS cross-file, communities (Leiden) e processes existem dos dois lados desde o SP3/SP6 do cartoengram, e desde o SP7 também routes/tools. O que ainda difere: (a) o GitNexus indexa Markdown/Vue, que o cartoengram não parseia (5 linguagens: Python/TS/TSX/JS/Rust) — isso explica sozinho o gap de NÓS em repositórios dominados por documentação, como o d3; (b) o GitNexus faz PDG/taint, fora do escopo v1; (c) o cartoengram não segue `references` de project TypeScript. Contagem de nós/arestas NÃO é medida de qualidade aqui: mais nós pode ser mais cobertura ou só outra unidade de contagem, e este benchmark não julga fidelidade — para isso existe a comparação de qualidade contra o oráculo. O gap de MEMÓRIA/TEMPO é o que este relatório mede, e é estrutural (Rust vs Node), não um efeito de escopo.";

/// Subconjunto de `RunResult` sem o stdout cru (que pode ser grande e não
/// interessa ao relatório final — só as contagens já extraídas dele).
#[derive(Debug, Clone, Serialize)]
pub struct RunResultLite {
    pub wall_secs: f64,
    pub max_rss_bytes: u64,
    pub status: RunStatus,
}

/// Uma linha da tabela: a execução de uma ferramenta (cartoengram ou
/// gitnexus) sobre um repo do corpus.
#[derive(Debug, Clone, Serialize)]
pub struct ToolRow {
    pub tool: String,
    pub run: RunResultLite,
    pub counts: Counts,
    pub index_bytes: u64,
}

/// As linhas (uma por ferramenta) medidas para um único repo do corpus.
#[derive(Debug, Clone, Serialize)]
pub struct RepoReport {
    pub repo: String,
    pub source_files: u64,
    pub rows: Vec<ToolRow>,
}

/// O relatório completo de uma corrida do benchmark.
#[derive(Debug, Clone, Serialize)]
pub struct BenchReport {
    pub host: String,
    pub date: String,
    pub caveat: String,
    pub repos: Vec<RepoReport>,
}

const BYTES_PER_MB: f64 = 1024.0 * 1024.0;

fn mb(bytes: u64) -> f64 {
    bytes as f64 / BYTES_PER_MB
}

fn fmt_count(count: Option<u64>) -> String {
    match count {
        Some(n) => n.to_string(),
        None => "-".to_string(),
    }
}

/// Linha de ganho ("Xx mais rápido, Yx menos RSS"), só quando as linhas
/// `cartoengram` e `gitnexus` (identificadas pelo campo `tool`, não pela
/// posição no vetor) têm ambas status `Ok`. Divide wall/RSS do gitnexus
/// pelo do cartoengram — um valor > 1 significa cartoengram mais rápido/leve.
fn gain_line(rows: &[ToolRow]) -> Option<String> {
    let cartoengram = rows.iter().find(|r| r.tool == "cartoengram")?;
    let gitnexus = rows.iter().find(|r| r.tool == "gitnexus")?;
    if cartoengram.run.status != RunStatus::Ok || gitnexus.run.status != RunStatus::Ok {
        return None;
    }
    if cartoengram.run.wall_secs <= 0.0 || cartoengram.run.max_rss_bytes == 0 {
        return None;
    }
    let speed_gain = gitnexus.run.wall_secs / cartoengram.run.wall_secs;
    let rss_gain = gitnexus.run.max_rss_bytes as f64 / cartoengram.run.max_rss_bytes as f64;
    Some(format!(
        "  ganho:         {speed_gain:.1}x mais rápido, {rss_gain:.1}x menos RSS"
    ))
}

/// Renderiza o relatório em texto simples (formato default do CLI).
pub fn render_text(r: &BenchReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "== cartoengram-bench ==  ({}, host: {})",
        r.date, r.host
    );

    for repo in &r.repos {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "repo: {} ({} arquivos-fonte)",
            repo.repo, repo.source_files
        );
        let _ = writeln!(
            out,
            "  {:<14}{:>10}{:>16}{:>14}{:>10}{:>10}{:>10}",
            "ferramenta", "wall(s)", "RSS-pico(MB)", "índice(MB)", "loc", "nós", "arestas"
        );
        for row in &repo.rows {
            let _ = writeln!(
                out,
                "  {:<14}{:>10.1}{:>16.1}{:>14.1}{:>10}{:>10}{:>10}   {}",
                row.tool,
                row.run.wall_secs,
                mb(row.run.max_rss_bytes),
                mb(row.index_bytes),
                fmt_count(row.counts.loc),
                fmt_count(row.counts.nodes),
                fmt_count(row.counts.edges),
                row.run.status
            );
        }
        if let Some(gain) = gain_line(&repo.rows) {
            let _ = writeln!(out, "{gain}");
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "{}", CAVEAT);
    out
}

/// Renderiza o relatório em markdown (para `--out arquivo.md`).
pub fn render_markdown(r: &BenchReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# cartoengram-bench");
    let _ = writeln!(out);
    let _ = writeln!(out, "Data: {} · host: {}", r.date, r.host);

    for repo in &r.repos {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "## {} ({} arquivos-fonte)",
            repo.repo, repo.source_files
        );
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|---|---|");
        for row in &repo.rows {
            let _ = writeln!(
                out,
                "| {} | {:.1} | {:.1} | {:.1} | {} | {} | {} | {} |",
                row.tool,
                row.run.wall_secs,
                mb(row.run.max_rss_bytes),
                mb(row.index_bytes),
                fmt_count(row.counts.loc),
                fmt_count(row.counts.nodes),
                fmt_count(row.counts.edges),
                row.run.status
            );
        }
        if let Some(gain) = gain_line(&repo.rows) {
            let _ = writeln!(out);
            let _ = writeln!(out, "**{}**", gain.trim());
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "> {}", CAVEAT);
    out
}

/// Renderiza o relatório em JSON (`serde_json::to_string_pretty`); o campo
/// `caveat` já está embutido em `BenchReport`, então aparece automaticamente.
pub fn render_json(r: &BenchReport) -> serde_json::Result<String> {
    serde_json::to_string_pretty(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::Counts;
    use crate::runner::RunStatus;

    fn sample() -> BenchReport {
        let row = |tool: &str, wall: f64, rss: u64, status| ToolRow {
            tool: tool.into(),
            run: RunResultLite {
                wall_secs: wall,
                max_rss_bytes: rss,
                status,
            },
            counts: Counts {
                loc: Some(100),
                nodes: Some(50),
                edges: Some(70),
            },
            index_bytes: 1024 * 1024,
        };
        BenchReport {
            host: "testhost".into(),
            date: "2026-07-07".into(),
            caveat: CAVEAT.into(),
            repos: vec![RepoReport {
                repo: "d3".into(),
                source_files: 15,
                rows: vec![
                    row("cartoengram", 2.0, 400 * 1024 * 1024, RunStatus::Ok),
                    row("gitnexus", 8.0, 1600 * 1024 * 1024, RunStatus::Ok),
                ],
            }],
        }
    }

    #[test]
    fn text_has_both_tools_gain_and_caveat() {
        let t = render_text(&sample());
        assert!(t.contains("cartoengram") && t.contains("gitnexus"));
        assert!(
            t.contains("4") && t.to_lowercase().contains("mais rápido"),
            "ganho 4x wall"
        );
        assert!(t.contains("MRO"), "ressalva presente");
    }

    #[test]
    fn crash_status_shows_no_gain_line() {
        let mut r = sample();
        r.repos[0].rows[1].run.status = RunStatus::Oom;
        let t = render_text(&r);
        assert!(t.to_lowercase().contains("oom"));
        // sem os dois ok, não há linha de ganho numérica
        assert!(!t.contains("mais rápido") || t.contains("n/a"));
    }

    #[test]
    fn json_and_md_carry_caveat() {
        let r = sample();
        assert!(render_markdown(&r).contains("MRO"));
        let j = serde_json::to_string(&r).unwrap();
        assert!(j.contains("MRO"));
    }

    #[test]
    fn none_counts_render_as_dash() {
        // Brief (Step 3) exige explicitamente célula "-" para Counts::None.
        // Nenhum outro teste exercitava esse branch (todos usam Some(..)).
        let mut r = sample();
        r.repos[0].rows[1].counts = Counts {
            loc: None,
            nodes: None,
            edges: None,
        };
        let t = render_text(&r);
        // A linha da ferramenta com counts None deve ter "-" nas 3 colunas
        // de contagem (loc/nós/arestas), não vazio nem "0".
        let gitnexus_line = t
            .lines()
            .find(|l| l.trim_start().starts_with("gitnexus"))
            .expect("linha do gitnexus deveria existir");
        assert_eq!(
            gitnexus_line.matches('-').count(),
            3,
            "esperava 3 células '-' (loc/nós/arestas) na linha: {gitnexus_line:?}"
        );

        let md = render_markdown(&r);
        let gitnexus_md_line = md
            .lines()
            .find(|l| l.starts_with("| gitnexus"))
            .expect("linha markdown do gitnexus deveria existir");
        assert_eq!(
            gitnexus_md_line.matches("| - ").count(),
            3,
            "esperava 3 células '-' na linha markdown: {gitnexus_md_line:?}"
        );
    }

    #[test]
    fn gain_line_independent_of_row_order() {
        // gain_line casa por nome da ferramenta (tool == "cartoengram"/
        // "gitnexus"), não por posição no vetor. Esse teste prova a
        // propriedade alegada: inverter a ordem de inserção (gitnexus
        // primeiro, cartoengram depois) não deve mudar o resultado do ganho.
        let mut r = sample();
        r.repos[0].rows.reverse();
        assert_eq!(r.repos[0].rows[0].tool, "gitnexus");
        assert_eq!(r.repos[0].rows[1].tool, "cartoengram");

        let t = render_text(&r);
        assert!(
            t.contains("4.0x mais rápido") && t.contains("4.0x menos RSS"),
            "ganho deveria ser 4x independente da ordem das linhas: {t:?}"
        );
    }
}
