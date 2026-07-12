//! SP6 Task 5: canal de insight do persist — Community/Process +
//! MEMBER_OF/STEP_IN_PROCESS (com `step` REAL) atravessam o MESMO atomic
//! swap dos nós/arestas/embeddings e ficam consultáveis via Cypher.

use cartoengram_ingest::{AnalyzeOptions, analyze};
use cartoengram_store::{
    CommunityNodeRow, InsightRows, PersistContext, ProcessNodeRow, ReadHandle, persist,
};
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/fixture")
}

#[test]
fn persist_carries_insight_through_the_swap() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (graph, _) = analyze(&fixture(), &AnalyzeOptions::default()).unwrap();
    let dest = tmp.path().join(".cartoengram");

    // Cadeia real da fixture (a.py): greet -> top -> helper. As rows abaixo
    // usam os uids REAIS desses símbolos — o COPY de rel exige que FROM
    // exista na tabela do prefixo do uid.
    let insight = InsightRows {
        communities: vec![CommunityNodeRow {
            id: "comm_0".into(),
            heuristic_label: "a".into(),
            cohesion: 0.75,
            symbol_count: 2,
        }],
        processes: vec![ProcessNodeRow {
            id: "proc_0_top".into(),
            heuristic_label: "top -> helper".into(),
            process_type: "internal-flow".into(),
            step_count: 2,
            communities: vec!["comm_0".into(), "comm_1".into()],
            entry_point_id: "Function:a.py:top@1".into(),
            terminal_id: "Function:a.py:helper@4".into(),
        }],
        member_of: vec![
            ("Function:a.py:top@1".into(), "comm_0".into()),
            ("Function:a.py:helper@4".into(), "comm_0".into()),
        ],
        steps: vec![
            ("Function:a.py:top@1".into(), "proc_0_top".into(), 1),
            ("Function:a.py:helper@4".into(), "proc_0_top".into(), 2),
        ],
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
            surface: None,
            fail_before_swap: false,
        },
    )
    .unwrap();
    assert_eq!(stats.insight_nodes_copied, 2, "1 Community + 1 Process");
    assert_eq!(
        stats.insight_edges_copied, 4,
        "2 MEMBER_OF + 2 STEP_IN_PROCESS"
    );

    let h = ReadHandle::open(&dest).unwrap();

    // MEMBER_OF símbolo→Community com as propriedades do oráculo
    // (REGRA lbug: pattern inline {type: ...}, nunca `r.type IN` em WHERE).
    let r = h
        .query(
            "MATCH (s:Function)-[r:CodeRelation {type: 'MEMBER_OF'}]->(c:Community) \
             RETURN s.name, c.heuristicLabel, c.cohesion, c.symbolCount, \
                    r.confidence, r.reason ORDER BY s.name",
        )
        .unwrap();
    assert_eq!(r.rows.len(), 2, "{r:?}");
    assert_eq!(
        r.rows[0],
        vec![
            json!("helper"),
            json!("a"),
            json!(0.75),
            json!(2),
            json!(1.0),
            json!("leiden-algorithm"),
        ]
    );
    assert_eq!(r.rows[1][0], json!("top"));

    // STEP_IN_PROCESS símbolo→Process com `step` REAL (1-indexed) e o array
    // `communities` do Process de volta como lista.
    let r = h
        .query(
            "MATCH (s:Function)-[r:CodeRelation {type: 'STEP_IN_PROCESS'}]->(p:Process) \
             RETURN s.name, p.id, p.processType, p.stepCount, p.communities, \
                    p.entryPointId, p.terminalId, r.step, r.reason ORDER BY r.step",
        )
        .unwrap();
    assert_eq!(r.rows.len(), 2, "{r:?}");
    assert_eq!(r.rows[0][0], json!("top"));
    assert_eq!(r.rows[0][7], json!(1));
    assert_eq!(r.rows[1][0], json!("helper"));
    assert_eq!(r.rows[1][7], json!(2));
    assert_eq!(r.rows[0][2], json!("internal-flow"));
    assert_eq!(r.rows[0][3], json!(2));
    assert_eq!(r.rows[0][4], json!(["comm_0", "comm_1"]), "{r:?}");
    assert_eq!(r.rows[0][5], json!("Function:a.py:top@1"));
    assert_eq!(r.rows[0][6], json!("Function:a.py:helper@4"));
    assert_eq!(r.rows[0][8], json!("trace-detection"));
}
