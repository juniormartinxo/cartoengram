//! Spike fail-fast (spec §8): valida os 2 riscos estruturais da SP5 —
//! (1) fastembed/arctic-embed-xs: API real, dims 384, sanidade semântica e a
//!     forma de embedar QUERY;
//! (2) sintaxe de FLOAT[N] em DDL + COPY CSV + leitura no lbug.
//!
//! O primeiro run baixa o modelo (~45-90 MB) para o cache FIXO da máquina
//! (Global Constraint do plano) — toda a suíte reusa.

fn model_cache() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").unwrap();
    std::path::PathBuf::from(home).join(".cartoengram/models")
}

fn cos(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    dot / (na * nb)
}

#[test]
fn fastembed_arctic_xs_dims_query_and_sanity() {
    use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
    // API real 5.17.2 (registro do spike): TextInitOptions (não InitOptions),
    // embed é &mut self, NÃO existe query_embed — e o ORÁCULO também não usa
    // prefixo de query no arctic (verificado no source), então a paridade é
    // embedar a query crua.
    let mut m = TextEmbedding::try_new(
        TextInitOptions::new(EmbeddingModel::SnowflakeArcticEmbedXS).with_cache_dir(model_cache()),
    )
    .unwrap();

    let v = m
        .embed(
            vec![
                "parse git diff hunks into line ranges",
                "map diff to changed symbols",
                "chocolate cake recipe with strawberries",
            ],
            None,
        )
        .unwrap();
    assert_eq!(v[0].len(), 384, "dims do arctic-embed-xs");
    assert!(
        cos(&v[0], &v[1]) > cos(&v[0], &v[2]),
        "par similar deveria vencer par distinto: {} vs {}",
        cos(&v[0], &v[1]),
        cos(&v[0], &v[2])
    );

    // QUERY embedding: forma exata registrada no relatório do spike.
    let q = m.embed(vec!["how are diffs parsed?"], None).unwrap();
    assert_eq!(q[0].len(), 384);
    // a query deve aproximar-se mais do doc de diff do que do bolo
    assert!(cos(&q[0], &v[0]) > cos(&q[0], &v[2]), "query sanity");
}

#[test]
fn lbug_float_array_copy_roundtrip() {
    use lbug::{Connection, Database, SystemConfig};
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("e.csv");
    // formato do array no CSV: validar aspas/colchetes (propósito do spike)
    std::fs::write(&csv, "\"e1\",\"n1\",\"[0.25,0.5,0.75]\"\n").unwrap();

    let db = Database::new(dir.path().join("toy"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    conn.query(
        "CREATE NODE TABLE E (id STRING, nodeId STRING, embedding FLOAT[3], PRIMARY KEY (id))",
    )
    .unwrap();
    conn.query(&format!("COPY E FROM '{}'", csv.display()))
        .unwrap();

    let result = conn
        .query("MATCH (e:E) RETURN e.nodeId, e.embedding")
        .unwrap();
    let row = result.into_iter().next().expect("1 linha");
    let s = format!("{:?}", row[1]);
    assert!(
        s.contains("0.25") && s.contains("0.75"),
        "array voltou: {s}"
    );
}
