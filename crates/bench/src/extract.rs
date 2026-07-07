//! Extração best-effort de LOC/nós/arestas do stdout de cada ferramenta.
//!
//! Nenhum dos dois formatos é garantido a longo prazo (o `--json` do
//! cartoengram é interno; o sumário do GitNexus é texto livre), então
//! qualquer falha de parse resulta em `None` para o campo afetado —
//! nunca panic, nunca erro propagado.

use serde::Serialize;
use serde_json::Value;

/// Contagens best-effort extraídas do stdout de uma ferramenta de análise.
///
/// Campos ausentes (parse falho, formato inesperado, dado não exposto pela
/// ferramenta) são `None` e devem ser renderizados como `-` na tabela.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub loc: Option<u64>,
    pub nodes: Option<u64>,
    pub edges: Option<u64>,
}

/// Extrai `Counts` do stdout JSON do `cartoengram analyze --json`.
///
/// Espera um objeto com `report.loc_total` (inteiro), `report.nodes_by_label`
/// (array de `[label, contagem]`) e `report.edges_by_type` (mesmo formato).
/// Qualquer desvio do formato esperado deixa o(s) campo(s) afetado(s) `None`.
pub fn from_cartoengram_json(stdout: &str) -> Counts {
    let Ok(v) = serde_json::from_str::<Value>(stdout) else {
        return Counts::default();
    };
    let report = &v["report"];

    let loc = report["loc_total"].as_u64();
    let nodes = sum_pairs(&report["nodes_by_label"]);
    let edges = sum_pairs(&report["edges_by_type"]);

    Counts { loc, nodes, edges }
}

/// Soma o segundo elemento de cada par `[label, contagem]` num array JSON.
/// Retorna `None` se o valor não for um array (best-effort).
fn sum_pairs(value: &Value) -> Option<u64> {
    let arr = value.as_array()?;
    let mut total: u64 = 0;
    for pair in arr {
        total += pair.get(1)?.as_u64()?;
    }
    Some(total)
}

/// Extrai `Counts` do stdout de texto livre do `gitnexus analyze`.
///
/// Formato real observado (sumário final, uma única linha):
/// `"1,779 nodes | 2,367 edges | 18 clusters | 5 flows"` — os números usam
/// vírgula como separador de milhares. Não há LOC no sumário do GitNexus,
/// então `loc` é sempre `None`. Se a linha de sumário não for encontrada ou
/// não bater com o padrão esperado, todos os campos ficam `None`.
pub fn from_gitnexus_stdout(stdout: &str) -> Counts {
    let mut counts = Counts::default();
    for line in stdout.lines() {
        if let Some(n) = extract_count_before_keyword(line, "nodes") {
            counts.nodes = Some(n);
        }
        if let Some(n) = extract_count_before_keyword(line, "edges") {
            counts.edges = Some(n);
        }
    }
    counts
}

/// Procura, case-insensitive, a palavra `keyword` na linha e, se encontrada,
/// tenta parsear o token numérico (possivelmente com vírgulas de milhar)
/// imediatamente anterior a ela.
fn extract_count_before_keyword(line: &str, keyword: &str) -> Option<u64> {
    // `to_ascii_lowercase` (não `to_lowercase`) é essencial aqui: ela só
    // altera A-Z e por isso é 1:1 em bytes. `to_lowercase()` pode mudar o
    // tamanho em bytes de certos caracteres Unicode (ex.: `İ`, U+0130, vira
    // "i" + combining dot above — de 2 para 3 bytes), o que desalinharia
    // `keyword_idx` em relação à string original `line` e causaria panic ao
    // fatiar `&line[..keyword_idx]`.
    let lower = line.to_ascii_lowercase();
    let keyword_idx = lower.find(keyword)?;
    let before = &line[..keyword_idx];
    let token = before.split_whitespace().next_back()?;
    token.replace(',', "").parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cartoengram_json_sums_labels_and_edges() {
        let j = r#"{"report":{"loc_total":120,
            "nodes_by_label":[["File",3],["Function",7]],
            "edges_by_type":[["DEFINES",9],["CALLS",4]]},
            "persist_ms":10,"db":{}}"#;
        let c = from_cartoengram_json(j);
        assert_eq!(c.loc, Some(120));
        assert_eq!(c.nodes, Some(10));
        assert_eq!(c.edges, Some(13));
    }

    #[test]
    fn cartoengram_json_garbage_is_all_none() {
        let c = from_cartoengram_json("not json");
        assert!(c.loc.is_none() && c.nodes.is_none() && c.edges.is_none());
    }

    #[test]
    fn gitnexus_scan_extracts_when_present() {
        // Amostra REAL capturada rodando `gitnexus analyze --force` no repo d3.
        let s = "  GitNexus Analyzer\n\n\n  Repository indexed successfully (6.8s)\n\n  1,779 nodes | 2,367 edges | 18 clusters | 5 flows\n  /home/junior/apps/community/d3\n";
        let c = from_gitnexus_stdout(s);
        assert_eq!(c.nodes, Some(1779));
        assert_eq!(c.edges, Some(2367));
        assert_eq!(c.loc, None);
    }

    #[test]
    fn gitnexus_scan_all_none_when_absent() {
        let c = from_gitnexus_stdout("some unrelated output\nwith no numbers matching\n");
        assert!(c.loc.is_none() && c.nodes.is_none() && c.edges.is_none());
    }

    #[test]
    fn gitnexus_scan_handles_unicode_prefix_without_panicking() {
        // `İ` (U+0130) tem 2 bytes em UTF-8, mas `to_lowercase()` a expande
        // para 3 bytes ("i" + combining dot above). Um prefixo repetido dessa
        // letra antes da palavra-chave faz o índice encontrado em `lower`
        // ultrapassar `line.len()` (medido na string original), causando
        // panic de "byte index out of bounds" ao fatiar `&line[..idx]`.
        // Regressão para o fix que trocou `to_lowercase()` por
        // `to_ascii_lowercase()` (1:1 em bytes, só afeta A-Z).
        let prefix = "İ".repeat(50);
        let line = format!("{prefix} 1,779 nodes | 2,367 edges");
        let c = from_gitnexus_stdout(&line);
        assert_eq!(c.nodes, Some(1779));
        assert_eq!(c.edges, Some(2367));
    }
}
