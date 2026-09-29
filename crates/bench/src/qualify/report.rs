//! Relatório markdown da linha de base do corpus. Só formatação.

use std::fmt::Write as _;

use super::model::CaseKind;
use super::{Report, Tally, describe_granularity};

const NOTE: &str = "As amostras e casos medem só o que declaram: não são estimativa de \
precisão global. Casos sintéticos são julgados em mundo fechado (toda aresta dos tipos \
julgados precisa estar prevista); amostras reais, em mundo aberto (só o vínculo anotado e \
as armadilhas). \"Granularidade\" significa que a relação existe entre os mesmos símbolos \
por nome e arquivo, mas com outro label, outra linha ou atribuída ao arquivo — é diferença \
de identidade, não ausência. O GitNexus é comparador, não gabarito.";

fn pct(v: Option<f64>) -> String {
    v.map_or("—".to_string(), |x| format!("{:.0}%", x * 100.0))
}

fn tally_row(out: &mut String, key: &str, t: &Tally) {
    let _ = writeln!(
        out,
        "| {key} | {} | {} | {} | {} | {} | {} | {} | {} |",
        t.expected,
        t.exact,
        t.granularity,
        t.missing,
        t.unexpected,
        t.not_run,
        pct(t.precision),
        pct(t.recall)
    );
}

fn kind(k: CaseKind) -> &'static str {
    match k {
        CaseKind::Positive => "positivo",
        CaseKind::Negative => "negativo",
        CaseKind::Inconclusive => "inconclusivo",
    }
}

pub fn render_markdown(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Linha de base do corpus de qualificação\n");
    let _ = writeln!(s, "- Data: {}", r.date);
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

    let _ = writeln!(s, "## Casos sintéticos positivos por linguagem\n");
    let head = "| Escopo | Esperadas | Exatas | Granularidade | Ausentes | Indevidas | Não executadas | Precisão | Recall |\n|---|---|---|---|---|---|---|---|---|";
    let _ = writeln!(s, "{head}");
    for (k, t) in &r.metrics.cases_by_language {
        tally_row(&mut s, k, t);
    }
    let _ = writeln!(
        s,
        "\n## Casos sintéticos positivos por construção\n\n{head}"
    );
    for (k, t) in &r.metrics.cases_by_construct {
        tally_row(&mut s, k, t);
    }

    let _ = writeln!(
        s,
        "\n## Relações fabricadas em casos negativos e inconclusivos\n\n| Linguagem | Indevidas |\n|---|---|"
    );
    for (k, n) in &r.metrics.fabricated_by_language {
        let _ = writeln!(s, "| {k} | {n} |");
    }

    let _ = writeln!(
        s,
        "\n## Amostras reais por linguagem (recall; mundo aberto)\n\n{head}"
    );
    for (k, t) in &r.metrics.samples_by_language {
        tally_row(&mut s, k, t);
    }

    let _ = writeln!(s, "\n## Construções declaradas sem amostra\n");
    if r.metrics.without_sample.is_empty() {
        let _ = writeln!(s, "Nenhuma.");
    } else {
        for w in &r.metrics.without_sample {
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
        let lim = match &c.limitation_signal {
            None => "—",
            Some(_) => "sem sinal",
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
            let forbidden = if o.forbidden_hits.contains(u) {
                " **(armadilha)**"
            } else {
                ""
            };
            let _ = writeln!(
                s,
                "- indevida: `{} {} -> {}`{forbidden}",
                u.rel, u.from, u.to
            );
        }
        if let Some(l) = &c.limitation_signal {
            let _ = writeln!(s, "- limitação: {l}");
        }
        let _ = writeln!(s);
    }

    let _ = writeln!(
        s,
        "## Amostras reais\n\n| Amostra | Repo | Linguagem | Construção | Relação esperada | cartoengram | GitNexus |\n|---|---|---|---|---|---|---|"
    );
    for sm in &r.samples {
        let mut status = sm.status.clone();
        if let (Some(o), "granularity") = (&sm.observed, sm.status.as_str()) {
            status = format!("granularidade: {}", describe_granularity(&sm.relation, o));
        }
        if !sm.forbidden_hits.is_empty() {
            status.push_str(&format!(" + {} armadilha(s)", sm.forbidden_hits.len()));
        }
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
            status,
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
            set.mode,
            set.observed_note.as_deref().unwrap_or("sem nota")
        );
        let _ = writeln!(s, "- Origem: {}\n", set.origin);
        let _ = writeln!(
            s,
            "| Consulta | cartoengram | GitNexus | Top do cartoengram |\n|---|---|---|---|"
        );
        for q in &set.queries {
            let rank = |r: Option<usize>| r.map_or("✗".to_string(), |p| format!("✓ {p}º"));
            let gn = match &q.gitnexus_top {
                Some(_) => rank(q.gitnexus_first_relevant),
                None => "ausente".to_string(),
            };
            let _ = writeln!(
                s,
                "| {} — {} | {} | {} | {} |",
                q.id,
                q.text,
                rank(q.first_relevant),
                gn,
                q.top.join("<br>")
            );
        }
        let _ = writeln!(s);
    }

    let _ = writeln!(s, "## Divergências ({})\n", r.divergences.len());
    for d in &r.divergences {
        let _ = writeln!(s, "- `{d}`");
    }
    s
}
