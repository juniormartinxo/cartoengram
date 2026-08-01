//! Writers RFC 4180 com content: agrupa nós por tabela (`table_for_label`) e
//! aresta por par (tabela do source, tabela do target); content é relido POR
//! ARQUIVO (um único `read_to_string` por File, símbolos fatiados do mesmo
//! buffer) — spec §5.

use crate::schema::table_for_label;
use cartoengram_graph::{FLAG_EXPORTED, KnowledgeGraph};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// `(tabela, caminho, nº de linhas)` por CSV de nó.
type NodeCsvs = Vec<(String, PathBuf, u64)>;
/// `(tabela do source, tabela do target, caminho, nº de linhas)` por CSV de relação.
type RelCsvs = Vec<(String, String, PathBuf, u64)>;

/// `node_csvs`: (tabela, path, linhas). `rel_csvs`: (from, to, path, linhas).
pub struct CsvOutput {
    pub node_csvs: NodeCsvs,
    pub rel_csvs: RelCsvs,
    pub csv_bytes: u64,
}

/// RFC 4180: campo sempre entre aspas; `"` vira `""`.
pub(crate) fn csv_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// CSV da tabela `CodeEmbedding` (SP5): colunas na ordem do DDL; o vetor vai
/// no formato de array validado no spike (`"[f1,f2,...]"`).
pub(crate) fn write_embeddings_csv(
    rows: &[crate::read::EmbeddingRow],
    out_dir: &Path,
) -> anyhow::Result<(PathBuf, u64)> {
    let path = out_dir.join("CodeEmbedding.csv");
    let mut w = BufWriter::new(File::create(&path)?);
    for r in rows {
        let vector = r
            .vector
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            w,
            "{},{},{},{},{},{},{}",
            csv_field(&r.id),
            csv_field(&r.node_id),
            csv_field(&r.chunk_index.to_string()),
            csv_field(&r.start_line.to_string()),
            csv_field(&r.end_line.to_string()),
            csv_field(&format!("[{vector}]")),
            csv_field(&r.content_hash),
        )?;
    }
    w.flush()?;
    Ok((path, rows.len() as u64))
}

/// CSVs da fase de insight (SP6): Community.csv/Process.csv + rel CSVs de
/// MEMBER_OF/STEP_IN_PROCESS agrupados pela TABELA do símbolo-fonte (prefixo
/// do uid), com `step` REAL nos steps. Retorna (node_csvs, rel_csvs) no
/// mesmo formato do `CsvOutput` para reuso do fluxo de COPY.
pub(crate) fn write_insight_csvs(
    rows: &crate::insight::InsightRows,
    out_dir: &Path,
) -> anyhow::Result<(NodeCsvs, RelCsvs)> {
    let mut node_csvs = Vec::new();
    let mut rel_csvs = Vec::new();

    if !rows.communities.is_empty() {
        let path = out_dir.join("Community.csv");
        let mut w = BufWriter::new(File::create(&path)?);
        for c in &rows.communities {
            // colunas do DDL: id, label, heuristicLabel, keywords[],
            // description, enrichedBy, cohesion, symbolCount
            writeln!(
                w,
                "{},{},{},{},{},{},{},{}",
                csv_field(&c.id),
                csv_field(&c.heuristic_label),
                csv_field(&c.heuristic_label),
                csv_field("[]"),
                csv_field(""),
                csv_field(""),
                csv_field(&c.cohesion.to_string()),
                csv_field(&c.symbol_count.to_string()),
            )?;
        }
        w.flush()?;
        node_csvs.push(("Community".to_string(), path, rows.communities.len() as u64));
    }

    if !rows.processes.is_empty() {
        let path = out_dir.join("Process.csv");
        let mut w = BufWriter::new(File::create(&path)?);
        for p in &rows.processes {
            // id, label, heuristicLabel, processType, stepCount,
            // communities[], entryPointId, terminalId
            writeln!(
                w,
                "{},{},{},{},{},{},{},{}",
                csv_field(&p.id),
                csv_field(&p.heuristic_label),
                csv_field(&p.heuristic_label),
                csv_field(&p.process_type),
                csv_field(&p.step_count.to_string()),
                csv_field(&format!("[{}]", p.communities.join(","))),
                csv_field(&p.entry_point_id),
                csv_field(&p.terminal_id),
            )?;
        }
        w.flush()?;
        node_csvs.push(("Process".to_string(), path, rows.processes.len() as u64));
    }

    // rels agrupados por (tabela do source → Community/Process)
    let table_of = |uid: &str| uid.split(':').next().unwrap_or("").to_string();
    let mut groups: HashMap<(String, &'static str), Vec<String>> = HashMap::new();
    for (uid, comm) in &rows.member_of {
        let line = format!(
            "{},{},{},{},{},{}",
            csv_field(uid),
            csv_field(comm),
            csv_field("MEMBER_OF"),
            csv_field("1.00"),
            csv_field("leiden-algorithm"),
            csv_field(""),
        );
        groups
            .entry((table_of(uid), "Community"))
            .or_default()
            .push(line);
    }
    for (uid, proc, step) in &rows.steps {
        let line = format!(
            "{},{},{},{},{},{}",
            csv_field(uid),
            csv_field(proc),
            csv_field("STEP_IN_PROCESS"),
            csv_field("1.00"),
            csv_field("trace-detection"),
            csv_field(&step.to_string()),
        );
        groups
            .entry((table_of(uid), "Process"))
            .or_default()
            .push(line);
    }
    let mut keys: Vec<_> = groups.keys().cloned().collect();
    keys.sort(); // determinismo dos CSVs
    for key in keys {
        let lines = &groups[&key];
        let (from, to) = &key;
        let path = out_dir.join(format!("rel_insight_{from}_{to}.csv"));
        let mut w = BufWriter::new(File::create(&path)?);
        for line in lines {
            writeln!(w, "{line}")?;
        }
        w.flush()?;
        rel_csvs.push((from.clone(), (*to).to_string(), path, lines.len() as u64));
    }

    Ok((node_csvs, rel_csvs))
}

/// CSVs da superfície (SP7): Route.csv/Tool.csv + rel CSVs de
/// HANDLES_ROUTE/HANDLES_TOOL/FETCHES/ENTRY_POINT_OF agrupados por par
/// (tabela do source, tabela do target) — mesmo formato do insight.
/// startLine/endLine/content ficam vazios (Route/Tool não têm span).
// Os `""` crus nas posições 4 e 5 são startLine/endLine, que o DDL declara
// INT64: campo vazio SEM aspas. As colunas de texto vizinhas usam
// csv_field(""), que produz `""` (dois bytes de aspas) — correto para
// STRING e inválido para INT64. A sugestão literal do clippy (inlinar os
// `""` no format string, ex.: "{},{},{},,,{},{},{},{}") é inócua nos bytes
// gerados — os `{}` somem e sobram as vírgulas, produzindo exatamente a
// mesma linha. O que de fato quebra o COPY de Route/Tool é trocar os `""`
// crus por csv_field(""), que passaria a emitir aspas onde o DDL exige
// INT64 vazio.
#[allow(clippy::write_literal)]
pub(crate) fn write_surface_csvs(
    rows: &crate::surface::SurfaceRows,
    out_dir: &Path,
) -> anyhow::Result<(NodeCsvs, RelCsvs)> {
    let mut node_csvs = Vec::new();
    let mut rel_csvs = Vec::new();

    if !rows.routes.is_empty() {
        let path = out_dir.join("Route.csv");
        let mut w = BufWriter::new(File::create(&path)?);
        for r in &rows.routes {
            // DDL: id, name, filePath, startLine, endLine, content,
            // description, method, handlerSymbolId
            writeln!(
                w,
                "{},{},{},{},{},{},{},{},{}",
                csv_field(&r.id),
                csv_field(&r.url),
                csv_field(&r.file_path),
                "",
                "",
                csv_field(""),
                csv_field(""),
                csv_field(r.method.as_deref().unwrap_or("")),
                csv_field(r.handler_symbol_id.as_deref().unwrap_or("")),
            )?;
        }
        w.flush()?;
        node_csvs.push(("Route".to_string(), path, rows.routes.len() as u64));
    }

    if !rows.tools.is_empty() {
        let path = out_dir.join("Tool.csv");
        let mut w = BufWriter::new(File::create(&path)?);
        for t in &rows.tools {
            // DDL: id, name, filePath, startLine, endLine, content, description
            writeln!(
                w,
                "{},{},{},{},{},{},{}",
                csv_field(&t.name),
                csv_field(&t.name),
                csv_field(&t.file_path),
                "",
                "",
                csv_field(""),
                csv_field(&t.description),
            )?;
        }
        w.flush()?;
        node_csvs.push(("Tool".to_string(), path, rows.tools.len() as u64));
    }

    // rels agrupados por (tabela do source, tabela do target); a tabela do
    // source de HANDLES_TOOL sai do prefixo do uid (File ou símbolo).
    let table_of = |uid: &str| uid.split(':').next().unwrap_or("").to_string();
    let mut groups: HashMap<(String, &'static str), Vec<String>> = HashMap::new();
    let push = |groups: &mut HashMap<(String, &'static str), Vec<String>>,
                from_table: String,
                to_table: &'static str,
                e: &crate::surface::SurfaceEdgeRow,
                ty: &str,
                conf: &str| {
        let line = format!(
            "{},{},{},{},{},{}",
            csv_field(&e.from_uid),
            csv_field(&e.to_id),
            csv_field(ty),
            csv_field(conf),
            csv_field(&e.reason),
            csv_field(""),
        );
        groups.entry((from_table, to_table)).or_default().push(line);
    };
    for e in &rows.handles_route {
        push(
            &mut groups,
            "File".to_string(),
            "Route",
            e,
            "HANDLES_ROUTE",
            "1.00",
        );
    }
    for e in &rows.handles_tool {
        push(
            &mut groups,
            table_of(&e.from_uid),
            "Tool",
            e,
            "HANDLES_TOOL",
            "1.00",
        );
    }
    for e in &rows.fetches {
        push(
            &mut groups,
            "File".to_string(),
            "Route",
            e,
            "FETCHES",
            "0.90",
        );
    }
    for e in &rows.entry_points_route {
        push(
            &mut groups,
            "Route".to_string(),
            "Process",
            e,
            "ENTRY_POINT_OF",
            "0.85",
        );
    }
    for e in &rows.entry_points_tool {
        push(
            &mut groups,
            "Tool".to_string(),
            "Process",
            e,
            "ENTRY_POINT_OF",
            "0.85",
        );
    }
    let mut keys: Vec<_> = groups.keys().cloned().collect();
    keys.sort(); // determinismo dos CSVs
    for key in keys {
        let lines = &groups[&key];
        let (from, to) = &key;
        let path = out_dir.join(format!("rel_surface_{from}_{to}.csv"));
        let mut w = BufWriter::new(File::create(&path)?);
        for line in lines {
            writeln!(w, "{line}")?;
        }
        w.flush()?;
        rel_csvs.push((from.clone(), (*to).to_string(), path, lines.len() as u64));
    }

    Ok((node_csvs, rel_csvs))
}

/// Span 1-based inclusivo `[start, end]`; sempre sem `\n` final (satura em
/// `end` além da última linha). Pública desde o SP5 — a fase de embeddings do
/// CLI fatia os mesmos spans dos símbolos.
pub fn slice_lines(source: &str, start: u32, end: u32) -> &str {
    let mut begin = None;
    let mut finish = source.len();
    let mut line = 1u32;
    let mut pos = 0usize;
    for seg in source.split_inclusive('\n') {
        if line == start {
            begin = Some(pos);
        }
        if line == end {
            finish = pos + seg.trim_end_matches('\n').len();
            break;
        }
        pos += seg.len();
        line += 1;
    }
    let begin = begin.unwrap_or(0);
    source[begin..finish.min(source.len()).max(begin)].trim_end_matches('\n')
}

/// Classificação de colunas por tabela — espelha os grupos de `schema.rs`
/// (`SYMBOL_COLS`, `CODE_ELEMENT_COLS`, casos especiais Method/Property/File/
/// Folder/Community/Process).
#[derive(Clone, Copy, PartialEq, Eq)]
enum TableKind {
    File,
    Folder,
    Symbol,
    Method,
    CodeElement,
    Property,
    Community,
    Process,
}

fn table_kind(table: &str) -> TableKind {
    match table {
        "File" => TableKind::File,
        "Folder" => TableKind::Folder,
        "Function" | "Class" | "Interface" | "Constructor" | "CodeElement" => TableKind::Symbol,
        "Method" => TableKind::Method,
        "Struct" | "Enum" | "Macro" | "Typedef" | "Union" | "Namespace" | "Trait" | "Impl"
        | "TypeAlias" | "Const" | "Static" | "Variable" | "Record" | "Delegate" | "Annotation"
        | "Template" | "Module" | "Route" | "Tool" | "Section" => TableKind::CodeElement,
        "Property" => TableKind::Property,
        "Community" => TableKind::Community,
        "Process" => TableKind::Process,
        other => unreachable!("tabela sem TableKind mapeado em csv.rs: {other}"),
    }
}

/// Tabelas sem coluna `content` (não precisam de re-leitura de arquivo).
fn content_bearing(kind: TableKind) -> bool {
    !matches!(
        kind,
        TableKind::Folder | TableKind::Community | TableKind::Process
    )
}

/// Nó pendente de escrita, aguardando o content (resolvido por arquivo).
struct Pending<'g> {
    table: &'static str,
    kind: TableKind,
    uid: &'g str,
    name: &'g str,
    file_path: &'g str,
    start: u32,
    end: u32,
    exported: bool,
}

/// Colunas do nó na ordem exata do DDL (Task 2), com `content` já resolvido.
fn node_fields(p: &Pending<'_>, content: &str) -> Vec<String> {
    let start = p.start.to_string();
    let end = p.end.to_string();
    let exported = if p.exported { "true" } else { "false" }.to_string();
    match p.kind {
        TableKind::File => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
            content.to_string(),
        ],
        TableKind::Folder => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
        ],
        TableKind::Symbol => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
            start,
            end,
            exported,
            content.to_string(),
            String::new(), // description
        ],
        TableKind::Method => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
            start,
            end,
            exported,
            content.to_string(),
            String::new(), // description
            String::new(), // parameterCount
            String::new(), // returnType
        ],
        TableKind::CodeElement => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
            start,
            end,
            content.to_string(),
            String::new(), // description
        ],
        TableKind::Property => vec![
            p.uid.to_string(),
            p.name.to_string(),
            p.file_path.to_string(),
            start,
            end,
            content.to_string(),
            String::new(), // description
            String::new(), // declaredType
        ],
        // Nunca alcançado no SP1 (nenhum grafo emite Community/Process), mas
        // mantido coerente com o DDL do oráculo caso surjam nós no futuro.
        TableKind::Community => vec![
            p.uid.to_string(),
            p.name.to_string(), // label
            String::new(),      // heuristicLabel
            String::new(),      // keywords
            String::new(),      // description
            String::new(),      // enrichedBy
            "0.00".to_string(), // cohesion
            "0".to_string(),    // symbolCount
        ],
        TableKind::Process => vec![
            p.uid.to_string(),
            p.name.to_string(), // label
            String::new(),      // heuristicLabel
            String::new(),      // processType
            "0".to_string(),    // stepCount
            String::new(),      // communities
            String::new(),      // entryPointId
            String::new(),      // terminalId
        ],
    }
}

struct TableWriter {
    writer: BufWriter<File>,
    path: PathBuf,
    rows: u64,
    bytes: u64,
}

impl TableWriter {
    fn create(path: PathBuf) -> anyhow::Result<Self> {
        let writer = BufWriter::new(File::create(&path)?);
        Ok(TableWriter {
            writer,
            path,
            rows: 0,
            bytes: 0,
        })
    }

    fn write_row(&mut self, fields: &[String]) -> anyhow::Result<()> {
        let mut line = fields
            .iter()
            .map(|f| csv_field(f))
            .collect::<Vec<_>>()
            .join(",");
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        self.rows += 1;
        self.bytes += line.len() as u64;
        Ok(())
    }
}

fn get_or_create_node_writer<'w>(
    writers: &'w mut HashMap<&'static str, TableWriter>,
    table: &'static str,
    dir: &Path,
) -> anyhow::Result<&'w mut TableWriter> {
    match writers.entry(table) {
        std::collections::hash_map::Entry::Occupied(e) => Ok(e.into_mut()),
        std::collections::hash_map::Entry::Vacant(e) => {
            let path = dir.join(format!("{table}.csv"));
            Ok(e.insert(TableWriter::create(path)?))
        }
    }
}

fn get_or_create_rel_writer<'w>(
    writers: &'w mut HashMap<(&'static str, &'static str), TableWriter>,
    from: &'static str,
    to: &'static str,
    dir: &Path,
) -> anyhow::Result<&'w mut TableWriter> {
    match writers.entry((from, to)) {
        std::collections::hash_map::Entry::Occupied(e) => Ok(e.into_mut()),
        std::collections::hash_map::Entry::Vacant(e) => {
            let path = dir.join(format!("{from}__{to}.csv"));
            Ok(e.insert(TableWriter::create(path)?))
        }
    }
}

/// Escreve todos os CSVs de nó (por tabela) e aresta (por par
/// source-table/target-table) prontos para `COPY ... FROM` (Task 5).
///
/// Label sem tabela (spec §5) → `panic!` com o uid do nó — índice inválido
/// não deve seguir adiante em silêncio.
pub fn write_all_csvs(
    graph: &KnowledgeGraph,
    repo_root: &Path,
    out_dir: &Path,
) -> anyhow::Result<CsvOutput> {
    let strings = graph.strings();
    let nodes_dir = out_dir.join("nodes");
    let rels_dir = out_dir.join("rels");
    std::fs::create_dir_all(&nodes_dir)?;
    std::fs::create_dir_all(&rels_dir)?;

    let mut node_writers: HashMap<&'static str, TableWriter> = HashMap::new();
    let mut groups: HashMap<&str, Vec<Pending<'_>>> = HashMap::new();

    // 1º passo: classifica cada nó (panic se label sem tabela); tabelas sem
    // content (Folder/Community/Process) são emitidas direto — nunca têm
    // arquivo para reler. As demais aguardam a leitura POR ARQUIVO abaixo.
    for node in graph.nodes() {
        let table = table_for_label(node.label).unwrap_or_else(|| {
            panic!(
                "nó sem tabela de destino no baseline CSV (spec §5): uid={}",
                strings.get(node.uid)
            )
        });
        let kind = table_kind(table);
        let pending = Pending {
            table,
            kind,
            uid: strings.get(node.uid),
            name: strings.get(node.name),
            file_path: strings.get(node.file),
            start: node.start_line,
            end: node.end_line,
            exported: node.flags & FLAG_EXPORTED != 0,
        };
        if content_bearing(kind) {
            groups.entry(pending.file_path).or_default().push(pending);
        } else {
            let w = get_or_create_node_writer(&mut node_writers, table, &nodes_dir)?;
            w.write_row(&node_fields(&pending, ""))?;
        }
    }

    // 2º passo: um único read_to_string por rel_path (ordem determinística),
    // depois fatia o buffer para File (inteiro) e símbolos (span de linhas).
    let mut rel_paths: Vec<&str> = groups.keys().copied().collect();
    rel_paths.sort_unstable();
    for rel_path in rel_paths {
        let pendings = groups
            .remove(rel_path)
            .expect("chave veio de groups.keys()");
        let content = if rel_path.is_empty() {
            String::new()
        } else {
            match std::fs::read_to_string(repo_root.join(rel_path)) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!(
                        "aviso: não foi possível ler '{rel_path}' para content CSV ({e}); usando content vazio"
                    );
                    String::new()
                }
            }
        };
        for p in &pendings {
            let field_content = match p.kind {
                TableKind::File => content.as_str(),
                _ => slice_lines(&content, p.start, p.end),
            };
            let w = get_or_create_node_writer(&mut node_writers, p.table, &nodes_dir)?;
            w.write_row(&node_fields(p, field_content))?;
        }
    }

    // 3º passo: arestas roteadas por (tabela do source, tabela do target).
    let mut rel_writers: HashMap<(&'static str, &'static str), TableWriter> = HashMap::new();
    for edge in graph.edges() {
        let src = graph.node(edge.source);
        let dst = graph.node(edge.target);
        let src_table = table_for_label(src.label).unwrap_or_else(|| {
            panic!(
                "aresta com source sem tabela no baseline CSV (spec §5): uid={}",
                strings.get(src.uid)
            )
        });
        let dst_table = table_for_label(dst.label).unwrap_or_else(|| {
            panic!(
                "aresta com target sem tabela no baseline CSV (spec §5): uid={}",
                strings.get(dst.uid)
            )
        });
        let confidence = format!("{:.2}", edge.confidence as f64 / 100.0);
        let fields = vec![
            strings.get(src.uid).to_string(),
            strings.get(dst.uid).to_string(),
            edge.ty.as_str().to_string(),
            confidence,
            strings.get(edge.reason).to_string(),
            String::new(), // step
        ];
        let w = get_or_create_rel_writer(&mut rel_writers, src_table, dst_table, &rels_dir)?;
        w.write_row(&fields)?;
    }

    // Fecha/flush tudo e soma bytes.
    let mut node_csvs = Vec::with_capacity(node_writers.len());
    let mut csv_bytes = 0u64;
    for (table, mut w) in node_writers {
        w.writer.flush()?;
        csv_bytes += w.bytes;
        node_csvs.push((table.to_string(), w.path, w.rows));
    }
    let mut rel_csvs = Vec::with_capacity(rel_writers.len());
    for ((from, to), mut w) in rel_writers {
        w.writer.flush()?;
        csv_bytes += w.bytes;
        rel_csvs.push((from.to_string(), to.to_string(), w.path, w.rows));
    }

    Ok(CsvOutput {
        node_csvs,
        rel_csvs,
        csv_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_field_escapes_rfc4180() {
        assert_eq!(csv_field("plain"), "\"plain\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_field("a,b\nc"), "\"a,b\nc\"");
        assert_eq!(csv_field("çãó"), "\"çãó\"");
    }

    #[test]
    fn slice_lines_is_inclusive_1_based() {
        let src = "l1\nl2\nl3\nl4\n";
        assert_eq!(slice_lines(src, 2, 3), "l2\nl3");
        assert_eq!(slice_lines(src, 1, 1), "l1");
        assert_eq!(slice_lines(src, 4, 99), "l4"); // end além do arquivo satura
    }

    #[test]
    fn write_all_csvs_routes_tables_pairs_and_confidence() {
        use cartoengram_graph::{Edge, EdgeType, FLAG_EXPORTED, KnowledgeGraph, Node, NodeLabel};
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("a.py"), "def top():\n    return 1\n").unwrap();

        let mut g = KnowledgeGraph::new();
        let mk = |g: &mut KnowledgeGraph, uid: &str, name: &str, file: &str, label, s, e, fl| {
            let uid = g.intern(uid);
            let name = g.intern(name);
            let file = g.intern(file);
            let lang = g.intern("python");
            g.add_node(Node {
                uid,
                name,
                file,
                lang,
                start_line: s,
                end_line: e,
                label,
                flags: fl,
            })
        };
        let f = mk(
            &mut g,
            "File:a.py",
            "a.py",
            "a.py",
            NodeLabel::File,
            0,
            0,
            0,
        );
        let t = mk(
            &mut g,
            "Function:a.py:top@1",
            "top",
            "a.py",
            NodeLabel::Function,
            1,
            2,
            FLAG_EXPORTED,
        );
        let r = g.intern("parse");
        g.add_edge(Edge {
            source: f,
            target: t,
            reason: r,
            ty: EdgeType::Defines,
            confidence: 100,
        });
        let r2 = g.intern("tier-1");
        g.add_edge(Edge {
            source: t,
            target: t,
            reason: r2,
            ty: EdgeType::Calls,
            confidence: 95,
        });

        let out = dir.path().join("csv");
        std::fs::create_dir_all(&out).unwrap();
        let res = write_all_csvs(&g, &repo, &out).unwrap();

        let file_csv =
            std::fs::read_to_string(&res.node_csvs.iter().find(|(t, ..)| t == "File").unwrap().1)
                .unwrap();
        assert!(
            file_csv.contains("\"def top():\n    return 1\n\""),
            "File.content = arquivo inteiro"
        );
        let fun_csv = std::fs::read_to_string(
            &res.node_csvs
                .iter()
                .find(|(t, ..)| t == "Function")
                .unwrap()
                .1,
        )
        .unwrap();
        assert!(
            fun_csv.contains("\"def top():\n    return 1\""),
            "símbolo = span 1..=2"
        );
        assert!(
            fun_csv.contains("\"true\"") || fun_csv.contains("true"),
            "isExported"
        );

        let pair = res
            .rel_csvs
            .iter()
            .find(|(f2, t2, ..)| f2 == "Function" && t2 == "Function")
            .unwrap();
        let rel_csv = std::fs::read_to_string(&pair.2).unwrap();
        assert!(rel_csv.contains("0.95"), "confidence 95 → 0.95");
        let pair_ff = res
            .rel_csvs
            .iter()
            .find(|(f2, t2, ..)| f2 == "File" && t2 == "Function")
            .unwrap();
        assert!(
            std::fs::read_to_string(&pair_ff.2)
                .unwrap()
                .contains("1.00")
        );
        assert!(res.csv_bytes > 0);
    }
}
