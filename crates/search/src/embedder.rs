//! Wrapper do fastembed (spec §4): arctic-embed-xs 384D, cache de modelo
//! persistente, lotes de 256. Query é embedada CRUA (sem prefixo) — paridade
//! com o oráculo, que também não usa o prefixo de query do arctic (verificado
//! no source; registrado no spike do Task 1).

use anyhow::{Context, Result};
use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use std::path::{Path, PathBuf};

/// Tamanho do lote de inferência. CALIBRADO EMPIRICAMENTE na aceitação SP5:
/// 256 (plano original) explodiu o RSS para ~15,8 GB no corpus do GitNexus —
/// as ativações de atenção do ONNX crescem com batch × seq² (batch 256 ×
/// 512 tokens ≈ GBs por camada materializada). Com 32, o pico fica na casa
/// de centenas de MB sem custo relevante de wall-clock (o compute domina).
pub const EMBED_BATCH: usize = 32;

/// Cache persistente do modelo (~87 MB no primeiro uso; depois é leitura
/// local): `$CARTOENGRAM_MODEL_CACHE` > `$CARTOENGRAM_HOME/models` >
/// `~/.cartoengram/models`. O override dedicado existe para testes que isolam
/// `CARTOENGRAM_HOME` em tempdir continuarem reusando o cache fixo da máquina
/// (Global Constraint do plano SP5 — download único por máquina).
pub fn model_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CARTOENGRAM_MODEL_CACHE") {
        return PathBuf::from(dir);
    }
    if let Some(home) = std::env::var_os("CARTOENGRAM_HOME") {
        return PathBuf::from(home).join("models");
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(".cartoengram/models")
}

pub struct Embedder {
    model: TextEmbedding,
}

impl Embedder {
    /// Carrega (baixando na primeira vez) o arctic-embed-xs. Sem rede e sem
    /// cache → erro acionável.
    pub fn new(cache_dir: &Path) -> Result<Embedder> {
        let model = TextEmbedding::try_new(
            TextInitOptions::new(EmbeddingModel::SnowflakeArcticEmbedXS)
                .with_cache_dir(cache_dir.to_path_buf()),
        )
        .with_context(|| {
            format!(
                "carregando o modelo snowflake-arctic-embed-xs (cache: '{}') — \
                 o primeiro uso baixa ~87 MB do Hugging Face Hub; verifique a \
                 rede ou pré-popule o cache",
                cache_dir.display()
            )
        })?;
        Ok(Embedder { model })
    }

    pub fn embed_batch(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let mut out = Vec::with_capacity(texts.len());
        for chunk in texts.chunks(EMBED_BATCH) {
            let vecs = self
                .model
                .embed(chunk.to_vec(), None)
                .context("gerando embeddings (fastembed)")?;
            out.extend(vecs);
        }
        Ok(out)
    }

    pub fn embed_query(&mut self, text: &str) -> Result<Vec<f32>> {
        let mut v = self
            .model
            .embed(vec![text.to_string()], None)
            .context("embedando a query (fastembed)")?;
        Ok(v.pop().unwrap_or_default())
    }
}
