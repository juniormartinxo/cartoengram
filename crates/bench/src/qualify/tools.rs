//! Drivers de caixa-preta: o executor fala com `cartoengram` e `gitnexus`
//! só pelos binários, como o resto do bench. Cada análise roda com um
//! registro global isolado (`CARTOENGRAM_HOME`/`GITNEXUS_HOME` num
//! diretório temporário), para não tocar nos índices do usuário.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::model::Relation;

/// Uma linha de resultado de busca, reduzida ao que o julgamento usa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub name: String,
    pub file: String,
    pub kind: String,
}

fn run(cmd: &mut Command, what: &str) -> Result<String> {
    let out = cmd.output().with_context(|| format!("executando {what}"))?;
    if !out.status.success() {
        bail!(
            "{what} falhou ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    String::from_utf8(out.stdout).with_context(|| format!("stdout de {what} não é UTF-8"))
}

/// Interpreta a tabela markdown do tool `cypher` (mesmo formato nos dois
/// lados). Falha alto se uma linha não tiver o número de colunas do
/// cabeçalho ou se a contagem divergir de `row_count` — nunca descarta
/// linha em silêncio.
pub fn parse_cypher_payload(payload: &str) -> Result<Vec<Vec<String>>> {
    let v: Value = serde_json::from_str(payload.trim()).context("payload do cypher não é JSON")?;
    // o gitnexus imprime `[]` quando não há linhas
    if v.as_array().is_some_and(|a| a.is_empty()) {
        return Ok(Vec::new());
    }
    let md = v["markdown"]
        .as_str()
        .context("payload do cypher sem markdown")?;
    let row_count = v["row_count"]
        .as_u64()
        .context("payload do cypher sem row_count")? as usize;
    if row_count == 0 {
        return Ok(Vec::new());
    }
    let mut lines = md.lines();
    let header = lines.next().context("tabela sem cabeçalho")?;
    let ncols = split_row(header).len();
    lines.next().context("tabela sem separador")?;
    let mut rows = Vec::with_capacity(row_count);
    for line in lines {
        let cells = split_row(line);
        if cells.len() != ncols {
            bail!(
                "linha com {} colunas (esperado {ncols}): {line}",
                cells.len()
            );
        }
        rows.push(cells);
    }
    if rows.len() != row_count {
        bail!("tabela com {} linhas, row_count {row_count}", rows.len());
    }
    Ok(rows)
}

fn split_row(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    inner.split(" | ").map(|c| c.trim().to_string()).collect()
}

pub struct Cartoengram<'a> {
    pub bin: &'a str,
}

impl Cartoengram<'_> {
    fn cmd(&self, home: &Path) -> Command {
        let mut c = Command::new(self.bin);
        c.env("CARTOENGRAM_HOME", home);
        c
    }

    /// `analyze` real (indexa e persiste no LadybugDB). Devolve o stdout
    /// JSON para o relatório registrar a versão analisada.
    pub fn analyze(&self, home: &Path, repo: &Path) -> Result<Value> {
        let out = run(
            self.cmd(home).arg("analyze").arg(repo).arg("--json"),
            "cartoengram analyze",
        )?;
        serde_json::from_str(out.trim()).context("stdout do analyze não é JSON")
    }

    /// Todas as arestas `CodeRelation` persistidas, lidas pela conexão
    /// read-only do `cypher`.
    pub fn relations(&self, home: &Path, repo: &Path) -> Result<Vec<Relation>> {
        let out = run(
            self.cmd(home)
                .arg("cypher")
                .arg("--repo")
                .arg(repo)
                .arg("MATCH (a)-[r:CodeRelation]->(b) RETURN a.id, r.type, b.id"),
            "cartoengram cypher",
        )?;
        let mut rels: Vec<Relation> = parse_cypher_payload(&out)?
            .into_iter()
            .map(|row| Relation {
                from: row[0].clone(),
                rel: row[1].clone(),
                to: row[2].clone(),
            })
            .collect();
        rels.sort();
        rels.dedup();
        Ok(rels)
    }

    /// `query --json`; devolve os resultados na ordem e a `note` do
    /// payload, que declara o modo (BM25-only quando não há vetores).
    pub fn search(
        &self,
        home: &Path,
        repo: &Path,
        text: &str,
        limit: usize,
    ) -> Result<(Vec<Hit>, Option<String>)> {
        let out = run(
            self.cmd(home)
                .arg("query")
                .arg("--repo")
                .arg(repo)
                .arg("--limit")
                .arg(limit.to_string())
                .arg("--json")
                .arg(text),
            "cartoengram query",
        )?;
        let v: Value = serde_json::from_str(out.trim()).context("stdout do query não é JSON")?;
        let hits = v["symbols"]
            .as_array()
            .context("payload do query sem symbols")?
            .iter()
            .map(|s| Hit {
                name: s["name"].as_str().unwrap_or_default().to_string(),
                file: s["filePath"].as_str().unwrap_or_default().to_string(),
                kind: s["kind"].as_str().unwrap_or_default().to_string(),
            })
            .collect();
        Ok((hits, v["note"].as_str().map(str::to_string)))
    }

    pub fn version(&self) -> String {
        tool_version(self.bin)
    }
}

pub struct Gitnexus<'a> {
    pub bin: &'a str,
}

impl Gitnexus<'_> {
    fn cmd(&self, home: &Path) -> Command {
        let mut c = Command::new(self.bin);
        c.env("GITNEXUS_HOME", home);
        c
    }

    pub fn available(&self) -> bool {
        Command::new(self.bin)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// Mesmos flags das goldens do SP3: sem git, sem skills/AGENTS.md.
    pub fn analyze(&self, home: &Path, repo: &Path) -> Result<()> {
        run(
            self.cmd(home)
                .current_dir(repo)
                .args(["analyze", "--force", "--skip-git", "--index-only"])
                .arg(repo),
            "gitnexus analyze",
        )?;
        Ok(())
    }

    /// Arestas do gitnexus normalizadas para o formato de id do
    /// cartoengram: o gitnexus não põe a linha no id e usa `startLine`
    /// 0-based, então o id vira `Label:caminho:nome@(startLine+1)`.
    pub fn relations(&self, home: &Path, repo: &Path) -> Result<Vec<Relation>> {
        let out = run(
            self.cmd(home).current_dir(repo).arg("cypher").arg(
                "MATCH (a)-[r:CodeRelation]->(b) \
                 RETURN a.id, a.startLine, r.type, b.id, b.startLine",
            ),
            "gitnexus cypher",
        )?;
        let mut rels: Vec<Relation> = parse_cypher_payload(&out)?
            .into_iter()
            .map(|row| Relation {
                from: normalize_gitnexus_id(&row[0], &row[1]),
                rel: row[2].clone(),
                to: normalize_gitnexus_id(&row[3], &row[4]),
            })
            .collect();
        rels.sort();
        rels.dedup();
        Ok(rels)
    }

    /// Arestas `rel` que saem do nó de origem `from` (id no formato do
    /// cartoengram), filtradas no servidor por arquivo e nome. Nos
    /// repositórios reais a consulta completa não serve: o stdout do
    /// `gitnexus cypher` é cortado em 64 KiB quando vai para um pipe.
    pub fn relations_from(
        &self,
        home: &Path,
        repo: &Path,
        rel: &str,
        from: &str,
    ) -> Result<Vec<Relation>> {
        let q = |s: &str| s.replace('\\', "\\\\").replace('\'', "\\'");
        let filter = match from.split_once(':') {
            Some(("File", path)) => format!("a.id = 'File:{}'", q(path)),
            _ => {
                let file = super::model::node_file(from).unwrap_or_default();
                let name = from
                    .rsplit_once('@')
                    .map_or(from, |(pn, _)| pn)
                    .rsplit_once(':')
                    .map_or("", |(_, n)| n);
                format!("a.filePath = '{}' AND a.name = '{}'", q(file), q(name))
            }
        };
        let stmt = format!(
            "MATCH (a)-[r:CodeRelation]->(b) WHERE {filter} AND r.type = '{}' \
             RETURN a.id, a.startLine, r.type, b.id, b.startLine",
            q(rel)
        );
        let out = run(
            self.cmd(home).current_dir(repo).arg("cypher").arg(stmt),
            "gitnexus cypher",
        )?;
        Ok(parse_cypher_payload(&out)?
            .into_iter()
            .map(|row| Relation {
                from: normalize_gitnexus_id(&row[0], &row[1]),
                rel: row[2].clone(),
                to: normalize_gitnexus_id(&row[3], &row[4]),
            })
            .collect())
    }

    /// Busca do gitnexus (`query`), reduzida aos símbolos definidos na
    /// ordem em que aparecem no payload. Comparador informativo.
    pub fn search(&self, home: &Path, repo: &Path, text: &str) -> Result<Vec<Hit>> {
        let out = run(
            self.cmd(home).current_dir(repo).arg("query").arg(text),
            "gitnexus query",
        )?;
        let v: Value = serde_json::from_str(out.trim()).context("stdout do query não é JSON")?;
        let mut hits = Vec::new();
        collect_hits(&v, &mut hits);
        Ok(hits)
    }

    pub fn version(&self) -> String {
        tool_version(self.bin)
    }
}

fn collect_hits(v: &Value, out: &mut Vec<Hit>) {
    match v {
        Value::Object(map) => {
            let name = map.get("name").and_then(Value::as_str);
            let file = map.get("filePath").and_then(Value::as_str);
            if let (Some(name), Some(file)) = (name, file) {
                let hit = Hit {
                    name: name.to_string(),
                    file: file.to_string(),
                    kind: map
                        .get("type")
                        .or_else(|| map.get("kind"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                };
                if !out.contains(&hit) {
                    out.push(hit);
                }
            }
            for child in map.values() {
                collect_hits(child, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect_hits(i, out)),
        _ => {}
    }
}

/// O gitnexus identifica símbolos como `Label:caminho:Dono.nome#aridade`,
/// sem linha, e usa `startLine` 0-based. Normaliza para o formato do
/// cartoengram (`Label:caminho:nome@linha`); o dono e a aridade saem do id
/// — diferenças que restarem (ex.: `Function` × `Method` em Rust) são
/// julgadas como granularidade.
pub fn normalize_gitnexus_id(id: &str, start_line: &str) -> String {
    let Some((label, rest)) = id.split_once(':') else {
        return id.to_string();
    };
    if label == "File" || label == "Folder" {
        return id.to_string();
    }
    let Some((path, name)) = rest.rsplit_once(':') else {
        return id.to_string();
    };
    let name = name.split('#').next().unwrap_or(name);
    let name = name.rsplit('.').next().unwrap_or(name);
    match start_line.parse::<u32>() {
        Ok(line) => format!("{label}:{path}:{name}@{}", line + 1),
        Err(_) => format!("{label}:{path}:{name}"),
    }
}

fn tool_version(bin: &str) -> String {
    Command::new(bin)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "indisponível".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cypher_table_and_checks_row_count() {
        let payload = r#"{"markdown":"| a.id | r.type | b.id |\n|---|---|---|\n| File:a.py | IMPORTS | File:b.py |","row_count":1}"#;
        let rows = parse_cypher_payload(payload).unwrap();
        assert_eq!(rows, vec![vec!["File:a.py", "IMPORTS", "File:b.py"]]);

        let wrong = r#"{"markdown":"| a | b |\n|---|---|\n| x | y |","row_count":2}"#;
        assert!(parse_cypher_payload(wrong).is_err());

        let bad_cols = r#"{"markdown":"| a | b |\n|---|---|\n| x | y | z |","row_count":1}"#;
        assert!(parse_cypher_payload(bad_cols).is_err());

        let empty = r#"{"markdown":"(empty result)","row_count":0}"#;
        assert!(parse_cypher_payload(empty).unwrap().is_empty());
        assert!(parse_cypher_payload("[]").unwrap().is_empty());
    }

    #[test]
    fn gitnexus_ids_gain_one_based_line() {
        assert_eq!(
            normalize_gitnexus_id("Function:a.py:use", "3"),
            "Function:a.py:use@4"
        );
        assert_eq!(normalize_gitnexus_id("File:a.py", "0"), "File:a.py");
        assert_eq!(
            normalize_gitnexus_id("Method:app.py:Report.render#0", "8"),
            "Method:app.py:render@9"
        );
        assert_eq!(
            normalize_gitnexus_id("Function:src/lib.rs:Counter.new#0", "5"),
            "Function:src/lib.rs:new@6"
        );
    }
}
