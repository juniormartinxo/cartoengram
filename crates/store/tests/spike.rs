//! Spike fail-fast (spec §9): valida build do lbug + API create/DDL/COPY/query
//! numa DB de brinquedo. Se este teste passa, a API assumida pelos Tasks 2-5 vale.

use lbug::{Connection, Database, SystemConfig};

#[test]
fn lbug_create_ddl_copy_query_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("toy");
    let csv_path = dir.path().join("users.csv");
    std::fs::write(&csv_path, "\"u1\",\"Ada\"\n\"u2\",\"Grace, \"\"a\"\"\"\n").unwrap();

    let db = Database::new(&db_path, SystemConfig::default()).unwrap();
    let conn = Connection::new(&db).unwrap();
    conn.query("CREATE NODE TABLE User (id STRING, name STRING, PRIMARY KEY (id))")
        .unwrap();
    conn.query("CREATE REL TABLE Knows (FROM User TO User, since INT64)")
        .unwrap();
    conn.query(&format!("COPY User FROM '{}'", csv_path.display()))
        .unwrap();

    let result = conn.query("MATCH (u:User) RETURN COUNT(*)").unwrap();
    let mut rows = 0u64;
    for row in result {
        // Primeira coluna da primeira linha = contagem.
        let v = format!("{:?}", row[0]);
        assert!(v.contains('2'), "esperava COUNT 2, veio {v}");
        rows += 1;
    }
    assert_eq!(rows, 1);

    // RFC 4180: aspas duplicadas dentro de campo devem sobreviver ao roundtrip.
    let result = conn
        .query("MATCH (u:User {id: 'u2'}) RETURN u.name")
        .unwrap();
    for row in result {
        let v = format!("{:?}", row[0]);
        assert!(v.contains("Grace"), "content com aspas não sobreviveu: {v}");
    }
}
