//! SP7 T6: canal de superfície do persist — Route/Tool +
//! HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF atravessam o MESMO
//! atomic swap e ficam consultáveis via Cypher com confidences/reasons
//! EXATOS do oráculo.

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{
    InsightRows, PersistContext, ProcessNodeRow, ReadHandle, RouteNodeRow, SurfaceEdgeRow,
    SurfaceRows, ToolNodeRow, persist,
};
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

fn edge(from: &str, to: &str, reason: &str) -> SurfaceEdgeRow {
    SurfaceEdgeRow {
        from_uid: from.to_string(),
        to_id: to.to_string(),
        reason: reason.to_string(),
    }
}

#[test]
fn persist_carries_surface_through_the_swap() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");

    // Uids REAIS da fixture (a.py / lib.ts) — o COPY de rel exige que o
    // FROM exista na tabela do prefixo do uid.
    let surface = SurfaceRows {
        routes: vec![
            RouteNodeRow {
                id: "GET /items".into(),
                url: "/items".into(),
                file_path: "a.py".into(),
                method: Some("GET".into()),
                handler_symbol_id: None,
            },
            RouteNodeRow {
                id: "/api/users".into(),
                url: "/api/users".into(),
                file_path: "lib.ts".into(),
                method: None,
                handler_symbol_id: Some("Function:a.py:top@1".into()),
            },
        ],
        tools: vec![ToolNodeRow {
            name: "query_codebase".into(),
            file_path: "a.py".into(),
            description: "Busca híbrida no grafo".into(),
        }],
        handles_route: vec![
            edge("File:a.py", "GET /items", "decorator-get"),
            edge("File:lib.ts", "/api/users", "nextjs-filesystem-route"),
        ],
        handles_tool: vec![edge(
            "Function:a.py:top@1",
            "query_codebase",
            "tool-definition",
        )],
        fetches: vec![edge(
            "File:lib.ts",
            "GET /items",
            "fetch-url-match|fetches:2",
        )],
        entry_points_route: vec![edge(
            "GET /items",
            "proc_0_top",
            "route-handler-entry-point",
        )],
        entry_points_tool: vec![edge(
            "query_codebase",
            "proc_0_top",
            "tool-handler-entry-point",
        )],
    };

    // Um Process real para os ENTRY_POINT_OF apontarem.
    let insight = InsightRows {
        communities: vec![],
        processes: vec![ProcessNodeRow {
            id: "proc_0_top".into(),
            heuristic_label: "top -> helper".into(),
            process_type: "intra_community".into(),
            step_count: 2,
            communities: vec![],
            entry_point_id: "Function:a.py:top@1".into(),
            terminal_id: "Function:a.py:helper@4".into(),
        }],
        member_of: vec![],
        steps: vec![],
    };

    let stats = persist(
        &graph,
        &PersistContext {
            repo_root: fixture(),
            dest_dir: dest.clone(),
            repo_name: "fixture".into(),
            last_commit: None,
            registry_dir: home.path().to_path_buf(),
            embeddings: vec![],
            insight: Some(insight),
            surface: Some(surface),
            fail_before_swap: false,
        },
    )
    .unwrap();
    assert_eq!(stats.surface_nodes_copied, 3, "2 Route + 1 Tool");
    assert_eq!(
        stats.surface_edges_copied, 6,
        "2 HANDLES_ROUTE + 1 HANDLES_TOOL + 1 FETCHES + 2 ENTRY_POINT_OF"
    );

    let h = ReadHandle::open(&dest).unwrap();

    // Route nodes: identidade (method, url) — GET /items e /api/users
    // (filesystem, method null) com handlerSymbolId.
    let r = h
        .query(
            "MATCH (rt:Route) RETURN rt.id, rt.name, rt.filePath, rt.method, \
             rt.handlerSymbolId ORDER BY rt.id",
        )
        .unwrap();
    assert_eq!(r.rows.len(), 2, "{r:?}");
    assert_eq!(
        r.rows[0],
        vec![
            json!("/api/users"),
            json!("/api/users"),
            json!("lib.ts"),
            json!(null),
            json!("Function:a.py:top@1"),
        ]
    );
    assert_eq!(
        r.rows[1],
        vec![
            json!("GET /items"),
            json!("/items"),
            json!("a.py"),
            json!("GET"),
            json!(null),
        ]
    );

    // Tool node com description.
    let r = h
        .query("MATCH (t:Tool) RETURN t.id, t.name, t.description")
        .unwrap();
    assert_eq!(
        r.rows,
        vec![vec![
            json!("query_codebase"),
            json!("query_codebase"),
            json!("Busca híbrida no grafo"),
        ]]
    );

    // HANDLES_ROUTE File→Route conf 1.0, reason = fonte da detecção.
    let r = h
        .query(
            "MATCH (f:File)-[r:CodeRelation {type: 'HANDLES_ROUTE'}]->(rt:Route) \
             RETURN f.filePath, rt.id, r.confidence, r.reason ORDER BY rt.id",
        )
        .unwrap();
    assert_eq!(
        r.rows,
        vec![
            vec![
                json!("lib.ts"),
                json!("/api/users"),
                json!(1.0),
                json!("nextjs-filesystem-route"),
            ],
            vec![
                json!("a.py"),
                json!("GET /items"),
                json!(1.0),
                json!("decorator-get"),
            ],
        ]
    );

    // HANDLES_TOOL símbolo-handler→Tool conf 1.0 reason tool-definition.
    let r = h
        .query(
            "MATCH (s:Function)-[r:CodeRelation {type: 'HANDLES_TOOL'}]->(t:Tool) \
             RETURN s.name, t.id, r.confidence, r.reason",
        )
        .unwrap();
    assert_eq!(
        r.rows,
        vec![vec![
            json!("top"),
            json!("query_codebase"),
            json!(1.0),
            json!("tool-definition"),
        ]]
    );

    // FETCHES File→Route conf 0.9, reason com |fetches:N.
    let r = h
        .query(
            "MATCH (f:File)-[r:CodeRelation {type: 'FETCHES'}]->(rt:Route) \
             RETURN f.filePath, rt.id, r.confidence, r.reason",
        )
        .unwrap();
    assert_eq!(
        r.rows,
        vec![vec![
            json!("lib.ts"),
            json!("GET /items"),
            json!(0.9),
            json!("fetch-url-match|fetches:2"),
        ]]
    );

    // ENTRY_POINT_OF Route/Tool→Process conf 0.85 com os reasons do oráculo.
    let r = h
        .query(
            "MATCH (rt:Route)-[r:CodeRelation {type: 'ENTRY_POINT_OF'}]->(p:Process) \
             RETURN rt.id, p.id, r.confidence, r.reason",
        )
        .unwrap();
    assert_eq!(
        r.rows,
        vec![vec![
            json!("GET /items"),
            json!("proc_0_top"),
            json!(0.85),
            json!("route-handler-entry-point"),
        ]]
    );
    let r = h
        .query(
            "MATCH (t:Tool)-[r:CodeRelation {type: 'ENTRY_POINT_OF'}]->(p:Process) \
             RETURN t.id, p.id, r.confidence, r.reason",
        )
        .unwrap();
    assert_eq!(
        r.rows,
        vec![vec![
            json!("query_codebase"),
            json!("proc_0_top"),
            json!(0.85),
            json!("tool-handler-entry-point"),
        ]]
    );
}
