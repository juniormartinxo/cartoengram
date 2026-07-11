//! Spike fail-fast (spec §9): valida build do lbug + API create/DDL/COPY/query
//! numa DB de brinquedo. Se este teste passa, a API assumida pelos Tasks 2-5 vale.

use lbug::{Connection, Database, SystemConfig, Value};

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

    // COUNT(*) exato: QueryResult é Iterator<Item = Vec<Value>>; uma única linha,
    // uma única coluna, valor Int64(2) — igualdade estrita, não substring.
    let mut result = conn.query("MATCH (u:User) RETURN COUNT(*)").unwrap();
    let row = result.next().expect("COUNT(*) deve produzir uma linha");
    assert_eq!(
        row.len(),
        1,
        "COUNT(*) deve ter exatamente 1 coluna: {row:?}"
    );
    assert_eq!(row[0], Value::Int64(2), "esperava COUNT(*) == 2");
    assert!(result.next().is_none(), "COUNT(*) deve produzir só 1 linha");

    // RFC 4180: vírgula dentro do campo E aspas duplicadas ("" -> ") devem
    // sobreviver ao roundtrip CSV -> COPY -> query, byte a byte.
    let mut result = conn
        .query("MATCH (u:User {id: 'u2'}) RETURN u.name")
        .unwrap();
    let row = result.next().expect("u2 deve existir");
    assert_eq!(
        row[0],
        Value::String("Grace, \"a\"".to_string()),
        "campo com vírgula + aspas escapadas não sobreviveu ao roundtrip"
    );
    assert!(
        result.next().is_none(),
        "id é PRIMARY KEY: só 1 linha para u2"
    );
}
