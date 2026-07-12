//! DDL baseline: 31 tabelas de nó + CodeRelation (spec §5).

use cartoengram_graph::NodeLabel;
use std::sync::LazyLock;

// Tabelas com isExported (símbolos TS/JS-like do baseline):
const SYMBOL_COLS: &str = "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
     isExported BOOLEAN, content STRING, description STRING, PRIMARY KEY (id)";
// Tabelas multi-linguagem sem isExported:
const CODE_ELEMENT_COLS: &str = "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
     content STRING, description STRING, PRIMARY KEY (id)";

/// Tabelas de nó tratadas como "símbolo" para o produto FROM/TO de CodeRelation
/// (todas exceto File, Folder, Community, Process, Route, Tool).
const SYMBOL_TABLES: &[&str] = &[
    "Function",
    "Class",
    "Interface",
    "Method",
    "Constructor",
    "CodeElement",
    "Struct",
    "Enum",
    "Macro",
    "Typedef",
    "Union",
    "Namespace",
    "Trait",
    "Impl",
    "TypeAlias",
    "Const",
    "Static",
    "Variable",
    "Property",
    "Record",
    "Delegate",
    "Annotation",
    "Template",
    "Module",
    "Section",
];

/// Tabelas estruturais/agregadas que NÃO são símbolos de código nomeados —
/// exclusão usada por `symbol_tables()`. `Section` fica de fora da busca de
/// símbolos: é nó de documento (markdown), não código.
const NON_SYMBOL_TABLES: &[&str] = &[
    "File",
    "Folder",
    "Community",
    "Process",
    "Route",
    "Tool",
    "Section",
    "CodeEmbedding",
];

/// Tabelas onde vivem símbolos de código consultáveis (SP4: busca e resolução
/// de símbolos do MCP). Derivada de `NODE_TABLE_DDL` menos `NON_SYMBOL_TABLES`
/// — derivação programática para não sofrer drift com o DDL.
pub fn symbol_tables() -> Vec<&'static str> {
    NODE_TABLE_DDL
        .iter()
        .map(|(name, _)| *name)
        .filter(|n| !NON_SYMBOL_TABLES.contains(n))
        .collect()
}

// concat! não aceita const &str — DDLs são montados uma vez em LazyLock.
pub static NODE_TABLE_DDL: LazyLock<Vec<(&'static str, String)>> = LazyLock::new(|| {
    let t = |name: &'static str, cols: &str| (name, format!("CREATE NODE TABLE `{name}` ({cols})"));
    vec![
        t(
            "File",
            "id STRING, name STRING, filePath STRING, content STRING, PRIMARY KEY (id)",
        ),
        t(
            "Folder",
            "id STRING, name STRING, filePath STRING, PRIMARY KEY (id)",
        ),
        t("Function", SYMBOL_COLS),
        t("Class", SYMBOL_COLS),
        t("Interface", SYMBOL_COLS),
        t("Constructor", SYMBOL_COLS),
        t("CodeElement", SYMBOL_COLS),
        t(
            "Method",
            "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
             isExported BOOLEAN, content STRING, description STRING, parameterCount INT32, \
             returnType STRING, PRIMARY KEY (id)",
        ),
        t("Struct", CODE_ELEMENT_COLS),
        t("Enum", CODE_ELEMENT_COLS),
        t("Macro", CODE_ELEMENT_COLS),
        t("Typedef", CODE_ELEMENT_COLS),
        t("Union", CODE_ELEMENT_COLS),
        t("Namespace", CODE_ELEMENT_COLS),
        t("Trait", CODE_ELEMENT_COLS),
        t("Impl", CODE_ELEMENT_COLS),
        t("TypeAlias", CODE_ELEMENT_COLS),
        t("Const", CODE_ELEMENT_COLS),
        t("Static", CODE_ELEMENT_COLS),
        t("Variable", CODE_ELEMENT_COLS),
        t(
            "Property",
            "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
             content STRING, description STRING, declaredType STRING, PRIMARY KEY (id)",
        ),
        t("Record", CODE_ELEMENT_COLS),
        t("Delegate", CODE_ELEMENT_COLS),
        t("Annotation", CODE_ELEMENT_COLS),
        t("Template", CODE_ELEMENT_COLS),
        t("Module", CODE_ELEMENT_COLS),
        // Community/Process: colunas reais do oráculo GitNexus schema.ts (via controller);
        // tabelas criadas mas vazias no SP2.
        t(
            "Community",
            "id STRING, label STRING, heuristicLabel STRING, keywords STRING[], \
             description STRING, enrichedBy STRING, cohesion DOUBLE, symbolCount INT32, \
             PRIMARY KEY (id)",
        ),
        t(
            "Process",
            "id STRING, label STRING, heuristicLabel STRING, processType STRING, \
             stepCount INT32, communities STRING[], entryPointId STRING, \
             terminalId STRING, PRIMARY KEY (id)",
        ),
        // SP7: Route ganha as colunas próprias do oráculo (method da
        // identidade #2289 e handlerSymbolId do resolvedor de handler);
        // Tool usa as colunas base (description já existe em
        // CODE_ELEMENT_COLS).
        t(
            "Route",
            "id STRING, name STRING, filePath STRING, startLine INT64, endLine INT64, \
             content STRING, description STRING, method STRING, handlerSymbolId STRING, \
             PRIMARY KEY (id)",
        ),
        t("Tool", CODE_ELEMENT_COLS),
        t("Section", CODE_ELEMENT_COLS),
        // SP5: vetores da busca semântica (espelha o CodeEmbedding do oráculo).
        // Fora de SYMBOL_TABLES (não é símbolo) e dos pares de CodeRelation.
        t(
            "CodeEmbedding",
            "id STRING, nodeId STRING, chunkIndex INT32, startLine INT64, endLine INT64, \
             embedding FLOAT[384], contentHash STRING, PRIMARY KEY (id)",
        ),
    ]
});

/// Pares FROM/TO do produto controlado (spec §5): File<->{File,Folder,símbolos},
/// Folder<->{Folder,File}, símbolos x símbolos (chamadas/heranças/generic),
/// Community/Process -> símbolos, {Route,Tool} <-> símbolos.
static REL_PAIRS: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    let mut pairs = Vec::new();
    pairs.push(("File", "File"));
    pairs.push(("File", "Folder"));
    for &s in SYMBOL_TABLES {
        pairs.push(("File", s));
    }
    pairs.push(("Folder", "Folder"));
    pairs.push(("Folder", "File"));
    for &a in SYMBOL_TABLES {
        for &b in SYMBOL_TABLES {
            pairs.push((a, b));
        }
    }
    for &s in SYMBOL_TABLES {
        pairs.push(("Community", s));
        pairs.push(("Process", s));
        // SP6: a direção REAL do oráculo é símbolo→Community (MEMBER_OF) e
        // símbolo→Process (STEP_IN_PROCESS); os pares invertidos acima
        // permanecem por compatibilidade (inofensivos, evitam churn de DDL).
        pairs.push((s, "Community"));
        pairs.push((s, "Process"));
        pairs.push(("Route", s));
        pairs.push(("Tool", s));
        pairs.push((s, "Route"));
        pairs.push((s, "Tool"));
    }
    // SP7 (surface): HANDLES_ROUTE/FETCHES (File→Route), HANDLES_TOOL
    // File→Tool (a variante símbolo→Tool já existe acima) e ENTRY_POINT_OF
    // (Route/Tool→Process).
    pairs.push(("File", "Route"));
    pairs.push(("File", "Tool"));
    pairs.push(("Route", "Process"));
    pairs.push(("Tool", "Process"));
    pairs
});

pub static REL_TABLE_DDL: LazyLock<String> = LazyLock::new(|| {
    let pairs = REL_PAIRS
        .iter()
        .map(|(from, to)| format!("FROM `{from}` TO `{to}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "CREATE REL TABLE CodeRelation ({pairs}, type STRING, confidence DOUBLE, reason STRING, step INT64)"
    )
});

/// Nome da tabela baseline para um `NodeLabel` emitível; `None` para labels sem
/// tabela no baseline (Project, Package, Decorator, Import, Type, BasicBlock).
pub fn table_for_label(label: NodeLabel) -> Option<&'static str> {
    use NodeLabel::*;
    match label {
        Project | Package | Decorator | Import | Type | BasicBlock => None,
        File => Some("File"),
        Folder => Some("Folder"),
        Module => Some("Module"),
        Class => Some("Class"),
        Function => Some("Function"),
        Method => Some("Method"),
        Variable => Some("Variable"),
        Interface => Some("Interface"),
        Enum => Some("Enum"),
        CodeElement => Some("CodeElement"),
        Community => Some("Community"),
        Process => Some("Process"),
        Struct => Some("Struct"),
        Macro => Some("Macro"),
        Typedef => Some("Typedef"),
        Union => Some("Union"),
        Namespace => Some("Namespace"),
        Trait => Some("Trait"),
        Impl => Some("Impl"),
        TypeAlias => Some("TypeAlias"),
        Const => Some("Const"),
        Static => Some("Static"),
        Property => Some("Property"),
        Record => Some("Record"),
        Delegate => Some("Delegate"),
        Annotation => Some("Annotation"),
        Constructor => Some("Constructor"),
        Template => Some("Template"),
        Section => Some("Section"),
        Route => Some("Route"),
        Tool => Some("Tool"),
    }
}

/// Todos os DDLs (31 nós + CodeRelation) na ordem: nós primeiro, depois a rel table.
pub fn all_ddl() -> impl Iterator<Item = &'static str> {
    NODE_TABLE_DDL
        .iter()
        .map(|(_, ddl)| ddl.as_str())
        .chain(std::iter::once(REL_TABLE_DDL.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cartoengram_graph::NodeLabel;
    use lbug::{Connection, Database, SystemConfig};

    #[test]
    fn ddl_executes_on_fresh_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("ddl"), SystemConfig::default()).unwrap();
        let conn = Connection::new(&db).unwrap();
        for ddl in all_ddl() {
            conn.query(ddl)
                .unwrap_or_else(|e| panic!("DDL rejeitado pelo engine: {e}\n{ddl}"));
        }
    }

    #[test]
    fn label_table_mapping() {
        assert_eq!(table_for_label(NodeLabel::Function), Some("Function"));
        assert_eq!(table_for_label(NodeLabel::File), Some("File"));
        assert_eq!(table_for_label(NodeLabel::Struct), Some("Struct"));
        assert_eq!(table_for_label(NodeLabel::BasicBlock), None);
        assert_eq!(table_for_label(NodeLabel::Import), None);
    }

    #[test]
    fn baseline_has_32_node_tables() {
        // 31 do baseline SP2 + CodeEmbedding (SP5, vetores da busca semântica)
        assert_eq!(NODE_TABLE_DDL.len(), 32);
    }
}
