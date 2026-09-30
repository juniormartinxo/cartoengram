//! Modelo do corpus de qualificação (`corpus/` na raiz do repositório) e
//! sua validação estrutural.
//!
//! Tudo aqui é declarativo: o que cada caso ESPERA, escrito a partir da
//! leitura do código da fixture, nunca da saída de uma ferramenta. A
//! validação só garante que o corpus é bem formado e cumpre os mínimos da
//! spec #1 (§Corpus e correção); ela não executa nada.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// As cinco linguagens da v1.
pub const LANGUAGES: [&str; 5] = ["python", "typescript", "tsx", "javascript", "rust"];

/// Tipos de relação que o corpus sabe julgar. `CALLS` inclui o uso JSX
/// (`<Comp />`), que o cartoengram representa como chamada.
pub const RELATIONS: [&str; 5] = [
    "CALLS",
    "IMPORTS",
    "EXTENDS",
    "IMPLEMENTS",
    "METHOD_OVERRIDES",
];

/// Mínimos da spec #1 por linguagem.
pub const MIN_POSITIVE_PER_LANGUAGE: usize = 4;
pub const MIN_NEGATIVE_PER_LANGUAGE: usize = 2;
/// Mínimo de locais de referência em código real (total).
pub const MIN_REAL_SAMPLES: usize = 20;
/// Número de consultas conceituais novas.
pub const CONCEPTUAL_QUERIES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseKind {
    /// Construção determinística: o conjunto esperado é exato.
    Positive,
    /// Nenhuma relação (ou só as listadas) deve existir: armadilha de
    /// homônimo, sombreamento, menção em string etc.
    Negative,
    /// A resposta correta depende de informação que a análise estática não
    /// tem: a ferramenta não pode fabricar relação e deve indicar o limite.
    Inconclusive,
}

impl CaseKind {
    pub fn is_negative_or_inconclusive(self) -> bool {
        matches!(self, CaseKind::Negative | CaseKind::Inconclusive)
    }
}

/// Status declarado de uma construção numa linguagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Supported,
    Limited,
    Unsupported,
}

/// Uma relação dirigida entre dois nós, nos ids do cartoengram
/// (`Label:caminho:nome@linha`, ou `File:caminho`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub struct Relation {
    pub rel: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Expectation {
    pub rel: String,
    pub from: String,
    pub to: String,
    /// Justificativa verificável no código (`arquivo:linha` + motivo).
    pub why: String,
    /// Construção exercitada por esta relação, quando difere da do caso
    /// (ex.: um `obj.m()` com receptor inferido por atribuição dentro de
    /// um caso de chamada local). As métricas por construção usam esta.
    #[serde(default)]
    pub construct: Option<String>,
}

impl Expectation {
    pub fn relation(&self) -> Relation {
        Relation {
            rel: self.rel.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Limitation {
    /// `ambiguous-target`, `dynamic`, `unsupported-construct`, `external`.
    pub kind: String,
    pub why: String,
}

/// `corpus/cases/<id>/expected.toml`. O código da fixture fica em
/// `corpus/cases/<id>/src/`, que é a raiz analisada.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub language: String,
    pub construct: String,
    pub kind: CaseKind,
    pub description: String,
    /// Tipos de relação julgados em mundo fechado: toda aresta desses
    /// tipos que sai de um nó da fixture precisa estar em `expect`.
    pub relations: Vec<String>,
    #[serde(default)]
    pub expect: Vec<Expectation>,
    /// Armadilhas explícitas: relações que NÃO podem aparecer.
    #[serde(default)]
    pub forbid: Vec<Expectation>,
    pub limitation: Option<Limitation>,
    #[serde(skip)]
    pub dir: PathBuf,
}

/// `corpus/constructs.toml`: construções declaradas e o suporte por
/// linguagem, com a evidência no código do cartoengram.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Construct {
    pub id: String,
    pub description: String,
    pub support: BTreeMap<String, Support>,
    pub evidence: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstructsFile {
    construct: Vec<Construct>,
}

/// Um repositório real com commit fixado.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RealRepo {
    pub name: String,
    /// Variável de ambiente que aponta o checkout; `default_path` aceita
    /// `~` e é relativo à raiz do cartoengram quando não absoluto.
    pub path_env: String,
    pub default_path: String,
    pub commit: String,
}

/// Um local de referência anotado em código real. Mundo aberto: mede-se
/// só se o vínculo esperado existe (e se as armadilhas não existem).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub id: String,
    pub repo: String,
    pub language: String,
    pub construct: String,
    pub rel: String,
    pub from: String,
    pub to: String,
    pub why: String,
    #[serde(default)]
    pub forbid: Vec<Expectation>,
}

impl Sample {
    pub fn relation(&self) -> Relation {
        Relation {
            rel: self.rel.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SamplesFile {
    repo: Vec<RealRepo>,
    sample: Vec<Sample>,
}

/// Item relevante de uma consulta. `symbol` casa por nome dentro de
/// `file`; só `file` casa o próprio arquivo ou qualquer símbolo nele.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Relevant {
    pub file: String,
    pub symbol: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub id: String,
    pub text: String,
    pub relevant: Vec<Relevant>,
    pub why: String,
}

/// Modo da busca medida: `lexical` (BM25, índice sem embeddings) ou
/// `hybrid` (BM25 + vetores).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    Lexical,
    Hybrid,
}

/// `corpus/search/<conjunto>.toml`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QuerySet {
    pub set: String,
    pub repo: String,
    pub mode: SearchMode,
    pub top_k: usize,
    /// Consultas conceituais novas (contam para o mínimo de dez) ou casos
    /// preservados de uma aceitação anterior.
    pub conceptual: bool,
    pub origin: String,
    pub query: Vec<Query>,
}

/// O corpus inteiro, carregado e validado.
#[derive(Debug, Clone)]
pub struct Corpus {
    pub root: PathBuf,
    pub constructs: Vec<Construct>,
    pub cases: Vec<Case>,
    pub repos: Vec<RealRepo>,
    pub samples: Vec<Sample>,
    pub query_sets: Vec<QuerySet>,
}

fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("lendo {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("interpretando {}", path.display()))
}

impl Corpus {
    /// Carrega `root` (normalmente `corpus/`) sem validar.
    pub fn load(root: &Path) -> Result<Corpus> {
        let constructs = read_toml::<ConstructsFile>(&root.join("constructs.toml"))?.construct;

        let mut cases = Vec::new();
        let cases_dir = root.join("cases");
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&cases_dir)
            .with_context(|| format!("lendo {}", cases_dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let mut case: Case = read_toml(&dir.join("expected.toml"))?;
            case.dir = dir;
            cases.push(case);
        }

        let samples_file: SamplesFile = read_toml(&root.join("real/samples.toml"))?;

        let mut query_sets = Vec::new();
        let search_dir = root.join("search");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&search_dir)
            .with_context(|| format!("lendo {}", search_dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        files.sort();
        for f in files {
            query_sets.push(read_toml(&f)?);
        }

        Ok(Corpus {
            root: root.to_path_buf(),
            constructs,
            cases,
            repos: samples_file.repo,
            samples: samples_file.sample,
            query_sets,
        })
    }

    pub fn construct(&self, id: &str) -> Option<&Construct> {
        self.constructs.iter().find(|c| c.id == id)
    }

    /// Suporte declarado para (construção, linguagem).
    pub fn support(&self, construct: &str, language: &str) -> Option<Support> {
        self.construct(construct)
            .and_then(|c| c.support.get(language).copied())
    }

    /// Todas as violações estruturais, em ordem estável. Vazio = válido.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        let langs: BTreeSet<&str> = LANGUAGES.into_iter().collect();
        let rels: BTreeSet<&str> = RELATIONS.into_iter().collect();

        let mut construct_ids = BTreeSet::new();
        for c in &self.constructs {
            if !construct_ids.insert(c.id.as_str()) {
                p.push(format!("construção duplicada: {}", c.id));
            }
            for lang in c.support.keys() {
                if !langs.contains(lang.as_str()) {
                    p.push(format!(
                        "construção {}: linguagem desconhecida {lang}",
                        c.id
                    ));
                }
            }
            if c.evidence.trim().is_empty() {
                p.push(format!("construção {}: sem evidência", c.id));
            }
        }

        let mut case_ids = BTreeSet::new();
        for case in &self.cases {
            let tag = format!("caso {}", case.id);
            if !case_ids.insert(case.id.as_str()) {
                p.push(format!("{tag}: id duplicado"));
            }
            if case.dir.file_name().and_then(|n| n.to_str()) != Some(case.id.as_str()) {
                p.push(format!("{tag}: id difere do nome do diretório"));
            }
            if !case.dir.join("src").is_dir() {
                p.push(format!("{tag}: falta src/"));
            }
            if !langs.contains(case.language.as_str()) {
                p.push(format!("{tag}: linguagem desconhecida {}", case.language));
            }
            if self.support(&case.construct, &case.language).is_none() {
                p.push(format!(
                    "{tag}: construção {} sem suporte declarado para {}",
                    case.construct, case.language
                ));
            }
            if case.relations.is_empty() {
                p.push(format!("{tag}: relations vazio"));
            }
            for r in &case.relations {
                if !rels.contains(r.as_str()) {
                    p.push(format!("{tag}: relação desconhecida {r}"));
                }
            }
            if case.description.trim().is_empty() {
                p.push(format!("{tag}: sem descrição"));
            }
            match case.kind {
                CaseKind::Positive => {
                    if case.expect.is_empty() {
                        p.push(format!("{tag}: positivo sem expect"));
                    }
                    if case.limitation.is_some() {
                        p.push(format!("{tag}: positivo não declara limitação"));
                    }
                }
                CaseKind::Negative => {
                    if case.forbid.is_empty() {
                        p.push(format!("{tag}: negativo precisa de forbid explícito"));
                    }
                }
                CaseKind::Inconclusive => {
                    if case.forbid.is_empty() {
                        p.push(format!("{tag}: inconclusivo precisa de forbid explícito"));
                    }
                    if case.limitation.is_none() {
                        p.push(format!("{tag}: inconclusivo precisa de limitation"));
                    }
                }
            }
            let mut seen = BTreeSet::new();
            for e in case.expect.iter().chain(&case.forbid) {
                if let Some(c) = &e.construct {
                    if self.support(c, &case.language).is_none() {
                        p.push(format!(
                            "{tag}: construção {c} sem suporte declarado para {}",
                            case.language
                        ));
                    }
                }
                if !case.relations.contains(&e.rel) {
                    p.push(format!("{tag}: {} fora de relations", e.rel));
                }
                if e.why.trim().is_empty() {
                    p.push(format!(
                        "{tag}: {} {} -> {} sem justificativa",
                        e.rel, e.from, e.to
                    ));
                }
                for id in [&e.from, &e.to] {
                    if let Err(msg) = NodeId::parse(id) {
                        p.push(format!("{tag}: {msg}"));
                    } else if let Some(file) = node_file(id) {
                        if !case.dir.join("src").join(file).is_file() {
                            p.push(format!("{tag}: arquivo {file} de {id} não existe em src/"));
                        }
                    }
                }
                if !seen.insert(e.relation()) {
                    p.push(format!(
                        "{tag}: relação repetida {} {} -> {}",
                        e.rel, e.from, e.to
                    ));
                }
            }
        }

        for lang in LANGUAGES {
            let of_lang = self.cases.iter().filter(|c| c.language == lang);
            let pos = of_lang
                .clone()
                .filter(|c| c.kind == CaseKind::Positive)
                .count();
            let neg = of_lang
                .filter(|c| c.kind.is_negative_or_inconclusive())
                .count();
            if pos < MIN_POSITIVE_PER_LANGUAGE {
                p.push(format!(
                    "{lang}: {pos} casos positivos (mínimo {MIN_POSITIVE_PER_LANGUAGE})"
                ));
            }
            if neg < MIN_NEGATIVE_PER_LANGUAGE {
                p.push(format!(
                    "{lang}: {neg} casos negativos/inconclusivos (mínimo {MIN_NEGATIVE_PER_LANGUAGE})"
                ));
            }
        }

        let repo_names: BTreeSet<&str> = self.repos.iter().map(|r| r.name.as_str()).collect();
        for r in &self.repos {
            if r.commit.len() != 40 || !r.commit.chars().all(|c| c.is_ascii_hexdigit()) {
                p.push(format!(
                    "repo {}: commit precisa ser o sha completo",
                    r.name
                ));
            }
        }
        let mut sample_ids = BTreeSet::new();
        for s in &self.samples {
            let tag = format!("amostra {}", s.id);
            if !sample_ids.insert(s.id.as_str()) {
                p.push(format!("{tag}: id duplicado"));
            }
            if !repo_names.contains(s.repo.as_str()) {
                p.push(format!("{tag}: repo desconhecido {}", s.repo));
            }
            if !langs.contains(s.language.as_str()) {
                p.push(format!("{tag}: linguagem desconhecida {}", s.language));
            }
            if self.support(&s.construct, &s.language).is_none() {
                p.push(format!(
                    "{tag}: construção {} sem suporte declarado para {}",
                    s.construct, s.language
                ));
            }
            if !rels.contains(s.rel.as_str()) {
                p.push(format!("{tag}: relação desconhecida {}", s.rel));
            }
            if s.why.trim().is_empty() {
                p.push(format!("{tag}: sem justificativa"));
            }
            for id in [&s.from, &s.to] {
                if let Err(msg) = NodeId::parse(id) {
                    p.push(format!("{tag}: {msg}"));
                }
            }
        }
        if self.samples.len() < MIN_REAL_SAMPLES {
            p.push(format!(
                "{} amostras reais (mínimo {MIN_REAL_SAMPLES})",
                self.samples.len()
            ));
        }
        for needed in ["import", "reexport", "cross-file-call", "jsx"] {
            let covered = self
                .samples
                .iter()
                .any(|s| sample_category(s) == Some(needed));
            if !covered {
                p.push(format!("amostras reais não cobrem {needed}"));
            }
        }

        let mut conceptual = 0;
        let mut query_ids = BTreeSet::new();
        for set in &self.query_sets {
            if !repo_names.contains(set.repo.as_str()) {
                p.push(format!("busca {}: repo desconhecido {}", set.set, set.repo));
            }
            if set.top_k == 0 {
                p.push(format!("busca {}: top_k zero", set.set));
            }
            if set.conceptual {
                conceptual += set.query.len();
            }
            for q in &set.query {
                if !query_ids.insert(q.id.as_str()) {
                    p.push(format!("consulta {}: id duplicado", q.id));
                }
                if q.relevant.is_empty() {
                    p.push(format!("consulta {}: conjunto relevante vazio", q.id));
                }
                if q.why.trim().is_empty() {
                    p.push(format!("consulta {}: sem justificativa", q.id));
                }
            }
        }
        if conceptual < CONCEPTUAL_QUERIES {
            p.push(format!(
                "{conceptual} consultas conceituais (mínimo {CONCEPTUAL_QUERIES})"
            ));
        }
        p
    }

    /// Falha com todas as violações de uma vez.
    pub fn validate(&self) -> Result<()> {
        let problems = self.problems();
        if problems.is_empty() {
            return Ok(());
        }
        bail!("corpus inválido:\n  - {}", problems.join("\n  - "))
    }
}

/// Categoria de cobertura exigida pela spec para as amostras reais,
/// derivada da construção declarada.
pub fn sample_category(s: &Sample) -> Option<&'static str> {
    let c = s.construct.as_str();
    if c.starts_with("jsx") {
        Some("jsx")
    } else if c.contains("reexport") {
        Some("reexport")
    } else if s.rel == "IMPORTS" {
        Some("import")
    } else if s.rel == "CALLS" && node_file(&s.from) != node_file(&s.to) {
        Some("cross-file-call")
    } else {
        None
    }
}

/// Id de nó no formato do cartoengram: `Label:caminho:nome@linha` (linha
/// 1-based da declaração) ou `File:caminho`. Único lugar que interpreta
/// esse formato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeId<'a> {
    pub label: &'a str,
    pub file: &'a str,
    /// `None` para `File`.
    pub name: Option<&'a str>,
    /// `None` para `File`.
    pub line: Option<u32>,
}

impl<'a> NodeId<'a> {
    pub fn parse(id: &'a str) -> std::result::Result<Self, String> {
        let Some((label, rest)) = id.split_once(':') else {
            return Err(format!("id sem label: {id}"));
        };
        if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(format!("label inválido em {id}"));
        }
        if label == "File" {
            if rest.is_empty() {
                return Err(format!("File sem caminho: {id}"));
            }
            return Ok(NodeId {
                label,
                file: rest,
                name: None,
                line: None,
            });
        }
        let Some((path_name, line)) = rest.rsplit_once('@') else {
            return Err(format!("id sem @linha: {id}"));
        };
        let line = match line.parse::<u32>() {
            Ok(l) if l > 0 => l,
            _ => return Err(format!("linha inválida (1-based) em {id}")),
        };
        let Some((file, name)) = path_name.rsplit_once(':') else {
            return Err(format!("id sem nome: {id}"));
        };
        if file.is_empty() || name.is_empty() {
            return Err(format!("id incompleto: {id}"));
        }
        Ok(NodeId {
            label,
            file,
            name: Some(name),
            line: Some(line),
        })
    }

    pub fn is_file(&self) -> bool {
        self.label == "File"
    }

    /// Mesmo símbolo do código — arquivo, nome e linha iguais —, admitindo
    /// label diferente (ex.: `Function` × `Method`). Homônimos no mesmo
    /// arquivo têm linhas diferentes e NÃO são o mesmo símbolo.
    pub fn same_symbol(&self, other: &NodeId) -> bool {
        self.file == other.file && self.name == other.name && self.line == other.line
    }
}

/// Caminho do arquivo de um id bem formado.
pub fn node_file(id: &str) -> Option<&str> {
    NodeId::parse(id).ok().map(|n| n.file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_ids_are_checked() {
        let f = NodeId::parse("Function:a/b.py:run@3").unwrap();
        assert_eq!((f.file, f.name, f.line), ("a/b.py", Some("run"), Some(3)));
        assert!(NodeId::parse("File:a/b.py").unwrap().is_file());
        assert!(NodeId::parse("Function:a/b.py:run").is_err());
        assert!(NodeId::parse("Function:a/b.py:run@0").is_err());
        assert!(NodeId::parse("a/b.py:run@3").is_err());
        let m = NodeId::parse("Method:a/b.py:run@3").unwrap();
        let other = NodeId::parse("Method:a/b.py:run@7").unwrap();
        assert!(f.same_symbol(&m));
        assert!(!m.same_symbol(&other));
        assert_eq!(node_file("Method:src/x.ts:go@9"), Some("src/x.ts"));
        assert_eq!(node_file("File:src/x.ts"), Some("src/x.ts"));
    }
}
