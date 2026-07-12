use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{GraphStore, LbugStore, PersistContext, persist};
use lbug::{Connection, Database, SystemConfig};
use std::path::Path;

fn fixture() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn ctx(dest: &Path, registry: &Path) -> PersistContext {
    PersistContext {
        repo_root: fixture(),
        dest_dir: dest.to_path_buf(),
        repo_name: "fixture".into(),
        last_commit: None,
        registry_dir: registry.to_path_buf(),
        embeddings: vec![],
        insight: None,
        surface: None,
        fail_before_swap: false,
    }
}

/// Hotfix 5.7: o `cartoengram.json` carrega `stats.embeddings` — o gate que
/// permite ao re-analyze PULAR a abertura do índice antigo (buffer pool de
/// 224 MiB) quando não há vetor nenhum a preservar.
#[test]
fn meta_records_embeddings_count() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");

    // sem embeddings → Some(0) explícito no JSON (distinto de índice antigo,
    // onde o campo é AUSENTE e a leitura dá None → caminho conservador)
    persist(&graph, &ctx(&dest, home.path())).unwrap();
    let meta: cartoengram_store::IndexMeta =
        serde_json::from_str(&std::fs::read_to_string(dest.join("cartoengram.json")).unwrap())
            .unwrap();
    assert_eq!(meta.stats.embeddings, Some(0));

    // com embeddings → Some(n)
    let mut c = ctx(&dest, home.path());
    c.embeddings = vec![cartoengram_store::EmbeddingRow {
        id: "Function:a.py:top@1#0".into(),
        node_id: "Function:a.py:top@1".into(),
        chunk_index: 0,
        start_line: 1,
        end_line: 2,
        vector: vec![0.5; 384],
        content_hash: "h".into(),
    }];
    persist(&graph, &c).unwrap();
    let meta: cartoengram_store::IndexMeta =
        serde_json::from_str(&std::fs::read_to_string(dest.join("cartoengram.json")).unwrap())
            .unwrap();
    assert_eq!(meta.stats.embeddings, Some(1));

    // meta pré-hotfix (campo ausente) → None na leitura, nunca erro
    let old = r#"{"name":"x","path":"/x","lastCommit":null,"indexedAt":"2026-01-01T00:00:00Z","stats":{"files":1,"nodes":2,"edges":3}}"#;
    let meta: cartoengram_store::IndexMeta = serde_json::from_str(old).unwrap();
    assert_eq!(meta.stats.embeddings, None);
}

fn count(conn: &Connection, q: &str) -> String {
    let mut result = conn.query(q).unwrap();
    result
        .next()
        .map(|row| format!("{:?}", row[0]))
        .unwrap_or_default()
}

#[test]
fn persist_roundtrip_counts_calls_and_content() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let (graph, report) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");
    let stats = persist(&graph, &ctx(&dest, home.path())).unwrap();
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());
    assert!(stats.db_bytes > 0);

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    let files = report
        .nodes_by_label
        .iter()
        .find(|(l, _)| l == "File")
        .unwrap()
        .1;
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains(&files.to_string()));
    let call = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN b.name",
    );
    assert!(call.contains("helper"), "CALLS top→helper: {call}");
    let conf = count(
        &conn,
        "MATCH (a:Function {name:'top'})-[r:CodeRelation {type:'CALLS'}]->(b) RETURN r.confidence",
    );
    // SP3 Task 12: CALLS não vem mais do tier-1 same-file (confidence 0.95)
    // — `top()` chamando `helper()` é um free-call sem receiver, resolvido
    // por `resolve::free_calls` (scope-chain, mesmo arquivo) com confidence
    // fixa 0.85 (`CALLS_CONFIDENCE`, reaproveitada de `receiver_calls`).
    assert!(conf.contains("0.85"), "confidence: {conf}");
    let content = count(&conn, "MATCH (f:Function {name:'helper'}) RETURN f.content");
    assert!(content.contains("def helper"), "content do span: {content}");
    // registry recebeu upsert
    let reg = cartoengram_store::list_repos(home.path()).unwrap();
    assert_eq!(reg.len(), 1);
    assert_eq!(reg[0].name, "fixture");
}

#[test]
fn failed_persist_preserves_previous_index() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // índice bom
    let mut bad = ctx(&dest, home.path());
    bad.fail_before_swap = true;
    assert!(persist(&graph, &bad).is_err()); // falha ANTES do swap

    // índice anterior segue consultável e tmp órfão não vaza para lbug/
    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));

    persist(&graph, &ctx(&dest, home.path())).unwrap(); // re-persist limpa órfãos e substitui
}

#[test]
fn graph_store_trait_delegates_to_free_function() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();

    let store: Box<dyn GraphStore> = Box::new(LbugStore);
    let stats = store.persist(&graph, &ctx(&dest, home.path())).unwrap();
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));
}

#[test]
fn persist_dest_dir_with_single_quote_in_path() {
    // repo_root/dest_dir são derivados do path do repo (user-controlled — ex.:
    // um clone sob `~/dev/john's-projects/repo`); os CSVs de staging e o
    // arquivo da DB temporária vivem sob dest_dir, e seus paths são
    // interpolados literalmente nas queries `COPY ... FROM '<path>'`. Sem
    // escaping, um path com aspas simples quebra a query Cypher.
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let quoted_root = tmp.path().join("it's-a-test");
    std::fs::create_dir_all(&quoted_root).unwrap();
    let dest = quoted_root.join(".cartoengram");
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let stats = persist(&graph, &ctx(&dest, home.path()))
        .expect("persist() deve suportar dest_dir com aspas simples no path");
    assert_eq!(stats.nodes_copied as usize, graph.node_count());
    assert_eq!(stats.edges_copied as usize, graph.edge_count());

    let db = Database::new(dest.join("lbug"), SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    assert!(count(&conn, "MATCH (f:File) RETURN COUNT(*)").contains('5'));
}

/// SP3 Task 12 — cobertura de pares no DDL (`REL_PAIRS`, `schema.rs`): as
/// arestas novas (EXTENDS/IMPLEMENTS/ACCESSES/METHOD_OVERRIDES/
/// METHOD_IMPLEMENTS/IMPORTS), produzidas pela pipeline de resolução real
/// sobre uma fixture multi-arquivo/multi-linguagem, precisam de um par
/// (tabela-origem, tabela-destino) já declarado em `REL_PAIRS` — senão o
/// `COPY CodeRelation ... (FROM=x, TO=y)` correspondente falha e `persist()`
/// devolve `Err`. `SYMBOL_TABLES` já é o produto cruzado completo (todo par
/// símbolo×símbolo) e `File`x{símbolo,File} também já está coberto — este
/// teste prova empiricamente que isso é SUFICIENTE (nenhum par novo
/// precisou ser adicionado para a Task 12), rodando `persist()` de ponta a
/// ponta e conferindo que TODA aresta do grafo foi copiada (nenhuma perdida
/// por falta de par).
#[test]
fn sp3_new_edge_types_persist_without_missing_rel_pairs() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(
        repo.join("animal.py"),
        "class Animal:\n    def speak(self):\n        return \"...\"\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("dog.py"),
        "from animal import Animal\n\n\nclass Dog(Animal):\n    def speak(self):\n        return \"Woof\"\n\n\ndef make_animal():\n    return Animal()\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("shape.ts"),
        "export interface Shape {\n  area(): number;\n}\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("circle.ts"),
        "import { Shape } from './shape';\n\nexport class Circle implements Shape {\n  radius: number = 1;\n\n  area(): number {\n    return this.radius * this.radius;\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("greet_trait.rs"),
        "trait Greetable {\n    fn greet(&self) {}\n}\n\nstruct RustCritter;\n\nimpl Greetable for RustCritter {\n    fn greet(&self) {}\n}\n",
    )
    .unwrap();

    let (graph, _report) = analyze(&repo, &AnalyzeOptions::default()).unwrap();
    // Sanidade: a fixture realmente produz os 6 tipos de aresta novos antes
    // de provar que `persist()` os aceita — senão o teste provaria menos do
    // que anuncia.
    for ty in [
        cartoengram_graph::EdgeType::Extends,
        cartoengram_graph::EdgeType::Implements,
        cartoengram_graph::EdgeType::Accesses,
        cartoengram_graph::EdgeType::MethodOverrides,
        cartoengram_graph::EdgeType::MethodImplements,
        cartoengram_graph::EdgeType::Imports,
        cartoengram_graph::EdgeType::Calls,
    ] {
        assert!(
            graph.edges_of_type(ty).count() > 0,
            "fixture deveria produzir >=1 aresta {ty:?} (checagem de sanidade do teste)"
        );
    }

    let home = tempfile::tempdir().unwrap();
    let dest = tmp.path().join(".cartoengram");
    let stats = persist(&graph, &ctx_for(&repo, &dest, home.path())).expect(
        "persist() não deveria falhar — todo par (tabela-origem, tabela-destino) das \
         arestas novas já deveria existir em REL_PAIRS (produto símbolo×símbolo + \
         File×{símbolo,File})",
    );
    assert_eq!(
        stats.edges_copied as usize,
        graph.edge_count(),
        "toda aresta do grafo deveria ter sido copiada — uma contagem menor indicaria \
         um par FROM/TO faltante silenciosamente ignorado"
    );
}

fn ctx_for(repo_root: &Path, dest: &Path, registry: &Path) -> PersistContext {
    PersistContext {
        repo_root: repo_root.to_path_buf(),
        dest_dir: dest.to_path_buf(),
        repo_name: "sp3-edge-coverage".into(),
        last_commit: None,
        registry_dir: registry.to_path_buf(),
        embeddings: vec![],
        insight: None,
        surface: None,
        fail_before_swap: false,
    }
}
