//! Dados do relatório da linha de base e sua formatação em markdown.

use std::fmt::Write as _;

use serde::Serialize;

use super::compare::Outcome;
use super::metrics::{Metrics, Tally};
use super::model::{CaseKind, Query, QuerySet, Relation, Sample, SearchMode, Support};
use super::tools::Hit;

/// Escopo executado: só os casos sintéticos (autocontidos, entram no
/// `gate`) ou também os repositórios reais e a busca, que dependem dos
/// checkouts fixados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    Synthetic,
    All,
}

impl Scope {
    /// A divergência pertence a este escopo? Usado pela catraca.
    pub fn covers(self, divergence: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::Synthetic => divergence.starts_with("case/"),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub date: String,
    pub scope: Scope,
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
    /// `ok` ou a falha (extração do commit fixado ou `analyze`). Uma falha
    /// não aborta o relatório: vira divergência e as amostras/consultas do
    /// repo ficam `not-run`.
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
    /// (chega com CRT-9). `None` quando o caso não declara limitação.
    pub limitation_signal: Option<String>,
    pub gitnexus: Option<Outcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SampleStatus {
    Exact,
    Granularity,
    Missing,
    /// O repositório não pôde ser analisado.
    NotRun,
}

impl SampleStatus {
    pub fn of(o: &Outcome) -> (Self, Option<Relation>) {
        if let Some(e) = o.exact.first() {
            (SampleStatus::Exact, Some(e.clone()))
        } else if let Some((_, a)) = o.granularity.first() {
            (SampleStatus::Granularity, Some(a.clone()))
        } else {
            (SampleStatus::Missing, None)
        }
    }

    /// Chave usada nas divergências (`sample/<id>/<chave>`).
    pub fn key(self) -> &'static str {
        match self {
            SampleStatus::Exact => "exact",
            SampleStatus::Granularity => "granularity",
            SampleStatus::Missing => "missing",
            SampleStatus::NotRun => "not-run",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SampleReport {
    pub id: String,
    pub repo: String,
    pub language: String,
    pub construct: String,
    pub category: Option<String>,
    pub relation: Relation,
    pub status: SampleStatus,
    pub observed: Option<Relation>,
    pub forbidden_hits: Vec<Relation>,
    pub gitnexus: Option<String>,
}

impl SampleReport {
    pub fn new(
        s: &Sample,
        status: SampleStatus,
        observed: Option<Relation>,
        forbidden_hits: Vec<Relation>,
        gitnexus: Option<String>,
    ) -> Self {
        SampleReport {
            id: s.id.clone(),
            repo: s.repo.clone(),
            language: s.language.clone(),
            construct: s.construct.clone(),
            category: super::model::sample_category(s).map(str::to_string),
            relation: s.relation(),
            status,
            observed,
            forbidden_hits,
            gitnexus,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct QueryReport {
    pub id: String,
    pub text: String,
    pub top: Vec<String>,
    /// Posição (1-based) do primeiro resultado relevante no top-k.
    pub first_relevant: Option<usize>,
    /// Consulta não executada (repo não analisado) ou que falhou.
    pub error: Option<String>,
    pub gitnexus_top: Option<Vec<String>>,
    pub gitnexus_first_relevant: Option<usize>,
}

impl QueryReport {
    pub fn new(q: &Query, top: Vec<String>, first_relevant: Option<usize>) -> Self {
        QueryReport {
            id: q.id.clone(),
            text: q.text.clone(),
            top,
            first_relevant,
            error: None,
            gitnexus_top: None,
            gitnexus_first_relevant: None,
        }
    }

    pub fn failed(q: &Query, error: String) -> Self {
        QueryReport {
            error: Some(error),
            ..QueryReport::new(q, Vec::new(), None)
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SearchSetReport {
    pub set: String,
    pub repo: String,
    pub mode: SearchMode,
    pub observed_note: Option<String>,
    pub top_k: usize,
    pub conceptual: bool,
    pub origin: String,
    pub hits: usize,
    pub total: usize,
    pub queries: Vec<QueryReport>,
}

impl SearchSetReport {
    pub fn new(set: &QuerySet, observed_note: Option<String>, queries: Vec<QueryReport>) -> Self {
        SearchSetReport {
            set: set.set.clone(),
            repo: set.repo.clone(),
            mode: set.mode,
            observed_note,
            top_k: set.top_k,
            conceptual: set.conceptual,
            origin: set.origin.clone(),
            hits: queries
                .iter()
                .filter(|q| q.first_relevant.is_some())
                .count(),
            total: queries.len(),
            queries,
        }
    }
}

pub fn hit_label(h: &Hit) -> String {
    format!("{} {} ({})", h.kind, h.name, h.file)
}

/// A relação observada que pareou por granularidade, lado a lado com a
/// esperada.
pub fn describe_granularity(expected: &Relation, actual: &Relation) -> String {
    let side = |e: &str, a: &str| (e != a).then(|| format!("{e} ≈ {a}"));
    [
        side(&expected.from, &actual.from),
        side(&expected.to, &actual.to),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("; ")
}

// ---------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------

const NOTE: &str = "As amostras e casos medem só o que declaram: não são estimativa de \
precisão global. Casos sintéticos são julgados em mundo fechado (toda aresta dos tipos \
julgados precisa estar prevista); amostras reais, em mundo aberto (só o vínculo anotado e \
as armadilhas). \"Granularidade\" é a mesma relação noutra identidade — os mesmos símbolos \
(arquivo, nome e linha) com outro label, o construtor no lugar do tipo, ou a origem \
atribuída ao arquivo; homônimos no mesmo arquivo são símbolos distintos. As taxas \
estritas contam só relações exatas; as \"c/ gran.\" contam também a granularidade como \
relação encontrada. O GitNexus é comparador, não gabarito.";

const TALLY_HEAD: &str = "| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |\n|---|---|---|---|---|---|---|---|---|---|---|";

fn pct(v: Option<f64>) -> String {
    v.map_or("—".to_string(), |x| format!("{:.0}%", x * 100.0))
}

fn tally_row(out: &mut String, key: &str, t: &Tally) {
    let _ = writeln!(
        out,
        "| {key} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
        t.expected,
        t.exact,
        t.granularity,
        t.missing,
        t.unexpected,
        t.not_run,
        pct(t.precision),
        pct(t.precision_with_granularity),
        pct(t.recall),
        pct(t.recall_with_granularity)
    );
}

fn tally_table<'a>(
    s: &mut String,
    title: &str,
    rows: impl IntoIterator<Item = (&'a String, &'a Tally)>,
) {
    let _ = writeln!(s, "## {title}\n\n{TALLY_HEAD}");
    for (k, t) in rows {
        tally_row(s, k, t);
    }
    let _ = writeln!(s);
}

fn kind(k: CaseKind) -> &'static str {
    match k {
        CaseKind::Positive => "positivo",
        CaseKind::Negative => "negativo",
        CaseKind::Inconclusive => "inconclusivo",
    }
}

fn mode(m: SearchMode) -> &'static str {
    match m {
        SearchMode::Lexical => "lexical",
        SearchMode::Hybrid => "híbrido",
    }
}

fn sample_status(sm: &SampleReport) -> String {
    let mut status = match (sm.status, &sm.observed) {
        (SampleStatus::Granularity, Some(o)) => {
            format!("granularidade: {}", describe_granularity(&sm.relation, o))
        }
        (other, _) => other.key().to_string(),
    };
    if !sm.forbidden_hits.is_empty() {
        status.push_str(&format!(" + {} armadilha(s)", sm.forbidden_hits.len()));
    }
    status
}

pub fn render_markdown(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Linha de base do corpus de qualificação\n");
    let _ = writeln!(s, "- Data: {}", r.date);
    let _ = writeln!(
        s,
        "- Escopo: {}",
        match r.scope {
            Scope::All => "casos sintéticos, repositórios reais e busca",
            Scope::Synthetic => "só casos sintéticos",
        }
    );
    let _ = writeln!(s, "- cartoengram: `{}`", r.cartoengram_version);
    let _ = writeln!(
        s,
        "- GitNexus (comparador): {}",
        r.gitnexus_version
            .as_deref()
            .map_or("ausente".to_string(), |v| format!("`{v}`"))
    );
    let _ = writeln!(s, "- Commit do corpus: `{}`", r.corpus_commit);
    for repo in &r.repos {
        let _ = writeln!(
            s,
            "- Repositório `{}` em `{}` — análise: {}; GitNexus: {}",
            repo.name,
            repo.commit,
            repo.analysis,
            repo.gitnexus.as_deref().unwrap_or("ausente")
        );
    }
    let _ = writeln!(s, "- Divergências: {}\n", r.divergences.len());
    let _ = writeln!(s, "> {NOTE}\n");

    let m = &r.metrics;
    tally_table(
        &mut s,
        "Todos os casos sintéticos por linguagem",
        &m.cases_all_by_language,
    );
    tally_table(
        &mut s,
        "Casos sintéticos positivos por linguagem",
        &m.cases_by_language,
    );
    tally_table(
        &mut s,
        "Casos sintéticos positivos por construção",
        &m.cases_by_construct,
    );
    tally_table(
        &mut s,
        "Casos negativos e inconclusivos por linguagem",
        &m.negatives_by_language,
    );
    if r.scope == Scope::All {
        tally_table(
            &mut s,
            "Amostras reais por linguagem (mundo aberto: sem precisão)",
            &m.samples_by_language,
        );
    }

    let _ = writeln!(s, "## Construções declaradas sem amostra\n");
    if m.without_sample.is_empty() {
        let _ = writeln!(s, "Nenhuma.");
    } else {
        for w in &m.without_sample {
            let _ = writeln!(s, "- {w}");
        }
    }

    let _ = writeln!(
        s,
        "\n## Casos\n\n| Caso | Tipo | Suporte | Esperadas | Exatas | Gran. | Ausentes | Indevidas | Armadilhas | Limitação | GitNexus (exatas/gran./ausentes/indevidas) |\n|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for c in &r.cases {
        let o = &c.outcome;
        let gn = c.gitnexus.as_ref().map_or("ausente".to_string(), |g| {
            format!(
                "{}/{}/{}/{}",
                g.exact.len(),
                g.granularity.len(),
                g.missing.len(),
                g.unexpected.len()
            )
        });
        let lim = if c.limitation_signal.is_some() {
            "sem sinal"
        } else {
            "—"
        };
        let _ = writeln!(
            s,
            "| {} | {} | {:?} | {} | {} | {} | {} | {} | {} | {} | {} |",
            c.id,
            kind(c.kind),
            c.support,
            c.expected,
            o.exact.len(),
            o.granularity.len(),
            o.missing.len(),
            o.unexpected.len(),
            o.forbidden_hits.len(),
            lim,
            gn
        );
    }

    let _ = writeln!(s, "\n### Detalhe das divergências dos casos\n");
    for c in &r.cases {
        let o = &c.outcome;
        if o.missing.is_empty()
            && o.granularity.is_empty()
            && o.unexpected.is_empty()
            && c.limitation_signal.is_none()
        {
            continue;
        }
        let _ = writeln!(s, "**{}** ({}, {})\n", c.id, c.language, c.construct);
        for m in &o.missing {
            let _ = writeln!(s, "- ausente: `{} {} -> {}`", m.rel, m.from, m.to);
        }
        for (e, a) in &o.granularity {
            let _ = writeln!(
                s,
                "- granularidade: `{} {} -> {}` — {}",
                e.rel,
                e.from,
                e.to,
                describe_granularity(e, a)
            );
        }
        for u in &o.unexpected {
            let trap = if o.forbidden_hits.contains(u) {
                " **(armadilha)**"
            } else {
                ""
            };
            let _ = writeln!(s, "- indevida: `{} {} -> {}`{trap}", u.rel, u.from, u.to);
        }
        if let Some(l) = &c.limitation_signal {
            let _ = writeln!(s, "- limitação: {l}");
        }
        let _ = writeln!(s);
    }

    if r.scope == Scope::Synthetic {
        render_divergences(&mut s, r);
        return s;
    }

    let _ = writeln!(
        s,
        "## Amostras reais\n\n| Amostra | Repo | Linguagem | Construção | Relação esperada | cartoengram | GitNexus |\n|---|---|---|---|---|---|---|"
    );
    for sm in &r.samples {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | `{} {} -> {}` | {} | {} |",
            sm.id,
            sm.repo,
            sm.language,
            sm.construct,
            sm.relation.rel,
            sm.relation.from,
            sm.relation.to,
            sample_status(sm),
            sm.gitnexus.as_deref().unwrap_or("ausente")
        );
    }

    let _ = writeln!(s, "\n## Busca\n");
    for set in &r.search {
        let _ = writeln!(
            s,
            "### `{}` — {}/{} com resultado relevante no top {}\n",
            set.set, set.hits, set.total, set.top_k
        );
        let _ = writeln!(
            s,
            "- Modo declarado: {} · observado: {}",
            mode(set.mode),
            set.observed_note.as_deref().unwrap_or("sem nota")
        );
        let _ = writeln!(s, "- Origem: {}\n", set.origin);
        let _ = writeln!(
            s,
            "| Consulta | cartoengram | GitNexus | Top do cartoengram |\n|---|---|---|---|"
        );
        for q in &set.queries {
            let rank = |r: Option<usize>| r.map_or("✗".to_string(), |p| format!("✓ {p}º"));
            let carto = match &q.error {
                Some(e) => format!("não executada: {e}"),
                None => rank(q.first_relevant),
            };
            let gn = match &q.gitnexus_top {
                Some(_) => rank(q.gitnexus_first_relevant),
                None => "ausente".to_string(),
            };
            let _ = writeln!(
                s,
                "| {} — {} | {} | {} | {} |",
                q.id,
                q.text,
                carto,
                gn,
                q.top.join("<br>")
            );
        }
        let _ = writeln!(s);
    }

    render_divergences(&mut s, r);
    s
}

fn render_divergences(s: &mut String, r: &Report) {
    let _ = writeln!(s, "## Divergências ({})\n", r.divergences.len());
    for d in &r.divergences {
        let _ = writeln!(s, "- `{d}`");
    }
}
