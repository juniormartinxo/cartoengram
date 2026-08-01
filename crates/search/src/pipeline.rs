//! Pipeline incremental de embeddings (spec §5.2): separa os chunks atuais em
//! REUSADOS (contentHash presente no índice antigo — vetor copiado de graça,
//! sobrevive a uid/linhas deslocadas) e PENDENTES (a embedar). A geração é
//! injetável (`FnMut`) — os testes unit nunca tocam o modelo real.

use crate::text::{Chunk, embedding_row_id};
use anyhow::Result;
use cartoengram_store::EmbeddingRow;
use std::collections::HashMap;

/// Callback de embedding: recebe os textos de um lote, devolve um vetor por
/// texto na MESMA ordem. O lote é responsabilidade do chamador (`Embedder`).
///
/// Parametrizado por `'a` (em vez de um alias sem lifetime) porque `dyn
/// FnMut` sem lifetime explícita em um `type` vira `+ 'static` por default
/// — diferente de `&mut dyn FnMut(...)` escrito direto na assinatura, que
/// elide para a lifetime da própria referência. Sem o parâmetro aqui, todo
/// closure não-`'static` (qualquer um que empreste uma variável local, como
/// `embedder` no CLI e nos testes) deixaria de compilar.
///
/// Em `generate` abaixo, a MESMA `'a` nomeia tanto a referência quanto o
/// bound do trait object (`&'a mut EmbedFn<'a>`) de propósito: elidir com
/// `&mut EmbedFn<'_>` introduziria DUAS lifetimes independentes (regra de
/// elision — cada `'_` em posição de entrada é fresca), com a constraint
/// mais fraca `'b: 'a` em vez de `'a == 'b` do `&mut dyn FnMut(...)`
/// inline. Nomear a lifetime uma única vez preserva o tipo original
/// exatamente.
pub type EmbedFn<'a> = dyn FnMut(&[String]) -> Result<Vec<Vec<f32>>> + 'a;

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct EmbedStats {
    pub generated: usize,
    pub reused: usize,
    /// Chunks que ficaram SEM vetor neste índice (sem `--embeddings`, falha
    /// parcial impossível — geração é tudo-ou-nada antes do persist).
    pub pending: usize,
}

pub struct EmbedPlan {
    /// Rows prontos (vetor reusado do índice antigo, metadados ATUAIS).
    pub reused_rows: Vec<EmbeddingRow>,
    /// Chunks sem vetor conhecido — candidatos à geração.
    pub pending: Vec<Chunk>,
}

/// Constrói o mapa de reuso a partir das linhas do índice ANTIGO.
pub fn old_vectors_by_hash(old: Vec<EmbeddingRow>) -> HashMap<String, Vec<f32>> {
    old.into_iter()
        .map(|r| (r.content_hash, r.vector))
        .collect()
}

pub fn plan(chunks: Vec<Chunk>, old_by_hash: &HashMap<String, Vec<f32>>) -> EmbedPlan {
    let mut reused_rows = Vec::new();
    let mut pending = Vec::new();
    for c in chunks {
        match old_by_hash.get(&c.content_hash) {
            Some(vector) => reused_rows.push(EmbeddingRow {
                id: embedding_row_id(&c.node_uid, c.chunk_index),
                node_id: c.node_uid,
                chunk_index: c.chunk_index,
                start_line: c.start_line,
                end_line: c.end_line,
                vector: vector.clone(),
                content_hash: c.content_hash,
            }),
            None => pending.push(c),
        }
    }
    EmbedPlan {
        reused_rows,
        pending,
    }
}

/// Embeda os pendentes via `embed` (lotes ficam a cargo do chamador/Embedder)
/// e devolve os rows novos. Erro em qualquer lote aborta tudo — nunca um
/// índice com vetores pela metade.
pub fn generate<'a>(pending: Vec<Chunk>, embed: &'a mut EmbedFn<'a>) -> Result<Vec<EmbeddingRow>> {
    if pending.is_empty() {
        return Ok(vec![]);
    }
    let texts: Vec<String> = pending.iter().map(|c| c.text.clone()).collect();
    let vectors = embed(&texts)?;
    anyhow::ensure!(
        vectors.len() == pending.len(),
        "embedder devolveu {} vetores para {} chunks",
        vectors.len(),
        pending.len()
    );
    Ok(pending
        .into_iter()
        .zip(vectors)
        .map(|(c, vector)| EmbeddingRow {
            id: embedding_row_id(&c.node_uid, c.chunk_index),
            node_id: c.node_uid,
            chunk_index: c.chunk_index,
            start_line: c.start_line,
            end_line: c.end_line,
            vector,
            content_hash: c.content_hash,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::chunks_for;

    fn old_row(hash: &str, val: f32) -> EmbeddingRow {
        EmbeddingRow {
            id: "old#0".into(),
            node_id: "old".into(),
            chunk_index: 0,
            start_line: 9,
            end_line: 9,
            vector: vec![val; 4],
            content_hash: hash.into(),
        }
    }

    #[test]
    fn plan_reuses_by_hash_with_current_metadata() {
        let chunks = chunks_for("F:a:f@10", "Function", "f", "a.py", 10, "body");
        let hash = chunks[0].content_hash.clone();
        let old = old_vectors_by_hash(vec![old_row(&hash, 0.7)]);
        let p = plan(chunks, &old);
        assert_eq!(p.reused_rows.len(), 1);
        assert!(p.pending.is_empty());
        // metadados são os ATUAIS (span novo), vetor é o antigo
        assert_eq!(p.reused_rows[0].start_line, 10);
        assert_eq!(p.reused_rows[0].node_id, "F:a:f@10");
        assert_eq!(p.reused_rows[0].vector, vec![0.7; 4]);
    }

    #[test]
    fn plan_splits_reused_and_pending_then_generate_fills() {
        let mut chunks = chunks_for("F:a:f@1", "Function", "f", "a.py", 1, "known body");
        chunks.extend(chunks_for(
            "F:a:g@5", "Function", "g", "a.py", 5, "new body",
        ));
        let known = chunks[0].content_hash.clone();
        let old = old_vectors_by_hash(vec![old_row(&known, 0.3)]);

        let p = plan(chunks, &old);
        assert_eq!((p.reused_rows.len(), p.pending.len()), (1, 1));

        let mut calls = 0;
        let rows = generate(p.pending, &mut |texts| {
            calls += 1;
            Ok(texts.iter().map(|_| vec![1.0f32; 4]).collect())
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].node_id, "F:a:g@5");
        assert_eq!(rows[0].id, "F:a:g@5#0");
    }

    #[test]
    fn generate_propagates_errors_and_checks_counts() {
        let chunks = chunks_for("F:a:f@1", "Function", "f", "a.py", 1, "x");
        assert!(generate(chunks.clone(), &mut |_| anyhow::bail!("sem rede")).is_err());
        assert!(
            generate(chunks, &mut |_| Ok(vec![])).is_err(),
            "contagem divergente deve falhar"
        );
        assert!(
            generate(vec![], &mut |_| unreachable!())
                .unwrap()
                .is_empty()
        );
    }
}
