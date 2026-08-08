//! Loader de `tsconfig.json`/`jsconfig.json` — a ÚNICA peça do caminho de
//! imports que toca disco. Produz um `TsconfigIndex` imutável e puro, que
//! `imports::paths` consulta sem nenhum I/O (ver o contrato no doc daquele
//! módulo: `FileSetIndex` segue o mesmo padrão).
//!
//! Oráculo: `import-resolvers/standard.ts` + `loadTsconfigPaths` do GitNexus.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Profundidade máxima da cadeia `extends`. Bound defensivo: o visited-set já
/// impede ciclo, isto limita cadeias patológicas mas legítimas.
const MAX_EXTENDS_DEPTH: usize = 16;

/// Aliases efetivos de um diretório, com a cadeia `extends` já achatada.
#[derive(Debug, Clone, PartialEq)]
pub struct TsconfigEntry {
    /// Diretório-base ABSOLUTO de `baseUrl`, já resolvido contra o diretório
    /// do config que o declarou. `None` quando nenhum config da cadeia
    /// declara `baseUrl`.
    pub base_dir: Option<PathBuf>,
    /// Diretório ABSOLUTO do config que declarou o `paths` efetivo — o nível
    /// da cadeia `extends` cujo `paths` "venceu" (o `paths` do filho
    /// SUBSTITUI o do pai inteiro; nunca faz merge de chaves, então só um
    /// nível "declara" o `paths` que está em vigor). `None` só quando
    /// `paths` está vazio em toda a cadeia.
    ///
    /// Consumido quando `base_dir` é `None`: a regra do TypeScript (desde a
    /// 4.1, que permite `paths` sem `baseUrl`) é resolver os alvos de
    /// `paths` relativos ao diretório do tsconfig que os declarou — NUNCA
    /// relativos à raiz do repositório crua. Quando `base_dir` está
    /// presente, ele sempre vence (um `baseUrl` explícito manda mais que a
    /// origem do `paths`).
    pub paths_dir: Option<PathBuf>,
    /// Patterns SEM garantia de ordem específica no vetor — a estratégia de
    /// resolução NÃO tenta na ordem de declaração. A regra real do
    /// TypeScript é por ESPECIFICIDADE: pattern exato (sem `*`) sempre vence
    /// os demais; entre patterns com `*`, vence o de PREFIXO MAIS LONGO antes
    /// do `*`. Não é ordem de declaração nem ordem alfabética (este `Vec`
    /// nasce de um `serde_json::Map`/`BTreeMap` sem `preserve_order` — as
    /// chaves já chegam aqui em ordem alfabética, não na ordem do arquivo) —
    /// `resolve_via_tsconfig` reordena por especificidade antes de tentar.
    pub paths: Vec<(String, Vec<String>)>,
}

/// Quantos configs foram lidos e quantos falharam. Vai para o report do
/// `analyze` — um config ilegível perde seus aliases (comportamento de hoje),
/// mas fica VISÍVEL em vez de sumir em silêncio.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TsconfigLoadStats {
    pub loaded: u32,
    pub failed: u32,
    /// Quantos elos de `extends` — em QUALQUER profundidade da cadeia, não só
    /// no config de topo — apontaram para um arquivo inexistente ou ilegível.
    /// Casos típicos: `extends` de pacote (`"@tsconfig/node18"`, resolvido
    /// via `node_modules`, que o scan da Task 2 nunca indexa) ou um caminho
    /// relativo quebrado (typo, arquivo movido).
    ///
    /// DIFERENTE de `failed`: aqui o config de TOPO carregou normalmente
    /// (conta em `loaded`) e sua `TsconfigEntry` segue valendo pelo que ele
    /// mesmo declara — o comportamento de ignorar o elo quebrado e seguir
    /// adiante é proposital (um `extends` quebrado não pode derrubar o
    /// config inteiro). Sem este contador, esse caminho ficaria
    /// indistinguível de "não havia `extends`" — este campo é a contabilidade
    /// que falta, não um sinal de erro.
    pub extends_unresolved: u32,
}

/// Mapa diretório → entry, consultado por proximidade do importer. PURO: não
/// lê disco nem env. Todo I/O acontece em `load`.
#[derive(Debug, Default)]
pub struct TsconfigIndex {
    /// Chave: diretório do config, RELATIVO à raiz do repo, separador `/`.
    /// Raiz do repo é a string vazia. `BTreeMap` para determinismo.
    by_dir: BTreeMap<String, TsconfigEntry>,
    /// Raiz do repositório com que este índice foi carregado. `base_dir` das
    /// entries é ABSOLUTO (precisa ser, para resolver `extends`), e a
    /// estratégia de alias da Task 4 tem que converter o resultado de volta
    /// para a convenção relativa de `FileSetIndex` — daí guardar a raiz aqui.
    repo_root: PathBuf,
}

/// Forma bruta do arquivo. `extends` aceita string OU array (TS 5.0+) — o
/// monorepo de referência usa as duas formas.
#[derive(Deserialize, Default)]
struct RawTsconfig {
    #[serde(default)]
    extends: Option<Extends>,
    #[serde(rename = "compilerOptions", default)]
    compiler_options: Option<RawCompilerOptions>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Extends {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Default)]
struct RawCompilerOptions {
    #[serde(rename = "baseUrl", default)]
    base_url: Option<String>,
    #[serde(default)]
    paths: Option<serde_json::Map<String, serde_json::Value>>,
}

impl TsconfigIndex {
    /// Índice vazio — para repositórios sem tsconfig e para os testes de
    /// `imports::paths`, que não devem depender de disco.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Casca IMPURA: lê os arquivos, achata `extends`, monta o índice.
    pub fn load(config_paths: &[PathBuf], repo_root: &Path) -> (Self, TsconfigLoadStats) {
        let mut by_dir = BTreeMap::new();
        let mut stats = TsconfigLoadStats::default();
        for cfg in config_paths {
            let mut visited = Vec::new();
            let mut extends_unresolved = 0u32;
            match flatten(cfg, &mut visited, 0, &mut extends_unresolved) {
                Some(entry) => {
                    stats.loaded += 1;
                    stats.extends_unresolved += extends_unresolved;
                    let dir = cfg.parent().unwrap_or(repo_root);
                    let key = rel_dir_key(dir, repo_root);
                    // `tsconfig.json` vence `jsconfig.json` no mesmo diretório
                    // (ordem alfabética do scan põe jsconfig antes).
                    by_dir.insert(key, entry);
                }
                None => stats.failed += 1,
            }
        }
        (
            Self {
                by_dir,
                repo_root: repo_root.to_path_buf(),
            },
            stats,
        )
    }

    /// Raiz do repositório com que este índice foi carregado. Usada pela
    /// estratégia de alias para converter caminhos absolutos de volta à
    /// convenção de `FileSetIndex`.
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Constrói um índice a partir de entries prontas — só para os testes de
    /// `imports::paths`, que não podem tocar disco (contrato daquele módulo).
    #[cfg(test)]
    pub fn from_entries_for_test(repo_root: &Path, entries: Vec<(String, TsconfigEntry)>) -> Self {
        Self {
            by_dir: entries.into_iter().collect(),
            repo_root: repo_root.to_path_buf(),
        }
    }

    /// PURA: entry aplicável a um importer, pelo config MAIS PRÓXIMO andando
    /// do diretório do importer até a raiz do repositório. `importer_rel` usa
    /// a convenção de `ScannedFile::rel_path` (separador `/`, relativo à raiz).
    pub fn for_importer(&self, importer_rel: &str) -> Option<&TsconfigEntry> {
        let mut dir = match importer_rel.rsplit_once('/') {
            Some((d, _)) => d,
            None => "",
        };
        loop {
            if let Some(e) = self.by_dir.get(dir) {
                return Some(e);
            }
            if dir.is_empty() {
                return None;
            }
            dir = match dir.rsplit_once('/') {
                Some((d, _)) => d,
                None => "",
            };
        }
    }
}

/// Lê um config e achata a cadeia `extends`. `None` = ilegível (conta em
/// `failed`). Um `extends` que aponta para arquivo ilegível ou inexistente é
/// IGNORADO — o config filho ainda vale pelo que ele mesmo declara, mas o elo
/// ignorado incrementa `*unresolved` (vira `TsconfigLoadStats::extends_unresolved`
/// em `load`, para não desaparecer em silêncio).
fn flatten(
    path: &Path,
    visited: &mut Vec<PathBuf>,
    depth: usize,
    unresolved: &mut u32,
) -> Option<TsconfigEntry> {
    if depth > MAX_EXTENDS_DEPTH {
        return Some(TsconfigEntry {
            base_dir: None,
            paths_dir: None,
            paths: Vec::new(),
        });
    }
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if visited.contains(&canon) {
        // Ciclo de `extends`: para aqui, sem erro.
        return Some(TsconfigEntry {
            base_dir: None,
            paths_dir: None,
            paths: Vec::new(),
        });
    }
    visited.push(canon);
    let texto = std::fs::read_to_string(path).ok()?;
    // serde_json NÃO aceita comentários nem trailing commas. JSONC em tsconfig
    // é comum no mundo real; ver §4.2 da spec para por que não fazemos strip
    // caseiro (uma string com `//` — uma URL — quebraria um strip ingênuo, e o
    // resultado seriam aliases ERRADOS em vez de nenhum).
    let raw: RawTsconfig = serde_json::from_str(&texto).ok()?;

    let dir = path.parent().unwrap_or(Path::new("."));

    // Pais primeiro; o filho sobrescreve depois.
    let mut base_dir = None;
    let mut paths = Vec::new();
    let mut paths_dir: Option<PathBuf> = None;
    if let Some(ext) = &raw.extends {
        let alvos: Vec<&String> = match ext {
            Extends::One(s) => vec![s],
            Extends::Many(v) => v.iter().collect(),
        };
        for alvo in alvos {
            let p = dir.join(alvo);
            // TS aceita `extends` sem `.json`. ANEXA o sufixo (não substitui
            // via `with_extension`) — um nome com ponto no meio, tipo
            // `tsconfig.base`, tem `.base` como "extensão" pra `Path`, e
            // `with_extension("json")` trocaria pra `tsconfig.json`,
            // perdendo o `base` e apontando pro arquivo errado (ou
            // inexistente) — M3 da revisão final.
            let p = if p.to_string_lossy().ends_with(".json") {
                p
            } else {
                let mut s = p.into_os_string();
                s.push(".json");
                PathBuf::from(s)
            };
            match flatten(&p, visited, depth + 1, unresolved) {
                Some(pai) => {
                    if pai.base_dir.is_some() {
                        base_dir = pai.base_dir;
                    }
                    if !pai.paths.is_empty() {
                        paths = pai.paths;
                        paths_dir = pai.paths_dir;
                    }
                }
                // Arquivo de `extends` inexistente ou ilegível: ignorado (o
                // filho segue valendo pelo que ele mesmo declara), mas
                // contado — ver doc de `TsconfigLoadStats::extends_unresolved`.
                None => *unresolved += 1,
            }
        }
    }

    if let Some(co) = raw.compiler_options {
        if let Some(b) = co.base_url {
            base_dir = Some(dir.join(b));
        }
        if let Some(m) = co.paths {
            // `paths` do filho SUBSTITUI o do pai inteiro (comportamento do
            // TypeScript — não faz merge de chaves) — e o diretório
            // declarante vira o DESTE nível, não mais o do pai.
            paths = m
                .into_iter()
                .map(|(k, v)| {
                    let alvos = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    (k, alvos)
                })
                .collect();
            paths_dir = Some(dir.to_path_buf());
        }
    }

    Some(TsconfigEntry {
        base_dir,
        paths_dir,
        paths,
    })
}

/// Diretório relativo à raiz, separador `/`; raiz vira string vazia.
fn rel_dir_key(dir: &Path, repo_root: &Path) -> String {
    dir.strip_prefix(repo_root)
        .unwrap_or(dir)
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escreve(dir: &std::path::Path, rel: &str, conteudo: &str) -> PathBuf {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, conteudo).unwrap();
        p
    }

    #[test]
    fn le_base_url_e_paths() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = escreve(
            dir.path(),
            "apps/web/tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":"src","paths":{"@c/*":["components/*"]}}}"#,
        );
        let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
        assert_eq!((stats.loaded, stats.failed), (1, 0));
        let e = idx.for_importer("apps/web/src/a.ts").expect("entry");
        assert_eq!(e.base_dir, Some(dir.path().join("apps/web/src")));
        assert_eq!(
            e.paths,
            vec![("@c/*".to_string(), vec!["components/*".to_string()])]
        );
    }

    #[test]
    fn extends_em_string_e_em_array_sao_equivalentes() {
        for (nome, forma) in [("str", r#""../base.json""#), ("arr", r#"["../base.json"]"#)] {
            let dir = tempfile::tempdir().unwrap();
            escreve(
                dir.path(),
                "base.json",
                r#"{"compilerOptions":{"baseUrl":".","paths":{"@x/*":["x/*"]}}}"#,
            );
            let cfg = escreve(
                dir.path(),
                "app/tsconfig.json",
                &format!(r#"{{"extends":{forma}}}"#),
            );
            let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
            assert_eq!((stats.loaded, stats.failed), (1, 0), "forma {nome}");
            let e = idx.for_importer("app/a.ts").expect("entry");
            assert_eq!(
                e.paths,
                vec![("@x/*".to_string(), vec!["x/*".to_string()])],
                "forma {nome}"
            );
        }
    }

    #[test]
    fn filho_vence_pai_e_paths_substitui_inteiro() {
        let dir = tempfile::tempdir().unwrap();
        escreve(
            dir.path(),
            "base.json",
            r#"{"compilerOptions":{"baseUrl":"raiz","paths":{"@pai/*":["pai/*"],"@so-pai/*":["sp/*"]}}}"#,
        );
        let cfg = escreve(
            dir.path(),
            "app/tsconfig.json",
            r#"{"extends":"../base.json","compilerOptions":{"baseUrl":"meu","paths":{"@filho/*":["filho/*"]}}}"#,
        );
        let (idx, _) = TsconfigIndex::load(&[cfg], dir.path());
        let e = idx.for_importer("app/a.ts").expect("entry");
        // baseUrl do filho vence, resolvido relativo ao DIRETORIO DO FILHO.
        assert_eq!(e.base_dir, Some(dir.path().join("app/meu")));
        // `paths` do filho SUBSTITUI o do pai inteiro — nao faz merge de chaves.
        let chaves: Vec<&str> = e.paths.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(chaves, vec!["@filho/*"]);
    }

    #[test]
    fn tsconfig_mais_proximo_do_importer_vence() {
        let dir = tempfile::tempdir().unwrap();
        let raiz = escreve(
            dir.path(),
            "tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@raiz/*":["r/*"]}}}"#,
        );
        let app = escreve(
            dir.path(),
            "apps/web/tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@app/*":["a/*"]}}}"#,
        );
        let (idx, _) = TsconfigIndex::load(&[raiz, app], dir.path());
        assert_eq!(
            idx.for_importer("apps/web/src/a.ts").unwrap().paths[0].0,
            "@app/*"
        );
        assert_eq!(
            idx.for_importer("outro/b.ts").unwrap().paths[0].0,
            "@raiz/*"
        );
    }

    #[test]
    fn json_ilegivel_conta_em_failed_sem_derrubar_o_resto() {
        let dir = tempfile::tempdir().unwrap();
        let bom = escreve(
            dir.path(),
            "tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@ok/*":["ok/*"]}}}"#,
        );
        // JSONC: serde_json nao aceita comentario. Perde os aliases, mas conta.
        let ruim = escreve(
            dir.path(),
            "app/tsconfig.json",
            "{\n  // comentario\n  \"compilerOptions\": {}\n}",
        );
        let (idx, stats) = TsconfigIndex::load(&[bom, ruim], dir.path());
        assert_eq!((stats.loaded, stats.failed), (1, 1));
        // O config ilegivel nao registra entry; o importer cai no da raiz.
        assert_eq!(idx.for_importer("app/a.ts").unwrap().paths[0].0, "@ok/*");
    }

    #[test]
    fn extends_para_arquivo_inexistente_conta_extends_unresolved() {
        let dir = tempfile::tempdir().unwrap();
        // "@tsconfig/node18"-like: aponta pra algo que o scan nunca indexou.
        let cfg = escreve(
            dir.path(),
            "app/tsconfig.json",
            r#"{"extends":"./nao-existe.json","compilerOptions":{"paths":{"@filho/*":["filho/*"]}}}"#,
        );
        let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
        // O config de TOPO carregou normalmente: extends quebrado nao e' `failed`.
        assert_eq!((stats.loaded, stats.failed), (1, 0));
        assert_eq!(stats.extends_unresolved, 1);
        // O filho continua valendo pelo que ele mesmo declara.
        let e = idx.for_importer("app/a.ts").expect("entry");
        assert_eq!(
            e.paths,
            vec![("@filho/*".to_string(), vec!["filho/*".to_string()])]
        );
    }

    #[test]
    fn extends_para_arquivo_ilegivel_conta_extends_unresolved() {
        let dir = tempfile::tempdir().unwrap();
        // JSONC: presente no disco, mas serde_json nao parseia.
        escreve(
            dir.path(),
            "base.json",
            "{\n  // comentario\n  \"compilerOptions\": {}\n}",
        );
        let cfg = escreve(
            dir.path(),
            "app/tsconfig.json",
            r#"{"extends":"../base.json","compilerOptions":{"paths":{"@filho/*":["filho/*"]}}}"#,
        );
        let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
        assert_eq!((stats.loaded, stats.failed), (1, 0));
        assert_eq!(stats.extends_unresolved, 1);
        let e = idx.for_importer("app/a.ts").expect("entry");
        assert_eq!(
            e.paths,
            vec![("@filho/*".to_string(), vec!["filho/*".to_string()])]
        );
    }

    #[test]
    fn extends_circular_nao_faz_loop() {
        let dir = tempfile::tempdir().unwrap();
        escreve(dir.path(), "a.json", r#"{"extends":"./b.json"}"#);
        escreve(dir.path(), "b.json", r#"{"extends":"./a.json"}"#);
        let cfg = escreve(dir.path(), "tsconfig.json", r#"{"extends":"./a.json"}"#);
        // Nao entra em loop infinito nem em panico; o resultado e' vazio.
        let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
        assert_eq!(stats.failed, 0);
        assert!(idx.for_importer("x.ts").unwrap().paths.is_empty());
    }

    #[test]
    fn index_vazio_nao_resolve_nada() {
        let idx = TsconfigIndex::empty();
        assert!(idx.for_importer("qualquer/a.ts").is_none());
    }

    #[test]
    fn extends_sem_sufixo_json_com_ponto_no_nome_resolve() {
        // M3 (revisão final): `with_extension("json")` via `Path::extension()`
        // acha ".base" como "extensão" de "tsconfig.base" e substitui em vez
        // de anexar — o elo se perde. `"extends": "../tsconfig.base"` (sem
        // `.json`) tem que resolver para `tsconfig.base.json`, não para
        // `tsconfig.json` (arquivo diferente, que aqui nem existe).
        let dir = tempfile::tempdir().unwrap();
        escreve(
            dir.path(),
            "tsconfig.base.json",
            r#"{"compilerOptions":{"paths":{"@base/*":["b/*"]}}}"#,
        );
        let cfg = escreve(
            dir.path(),
            "app/tsconfig.json",
            r#"{"extends":"../tsconfig.base"}"#,
        );
        let (idx, stats) = TsconfigIndex::load(&[cfg], dir.path());
        assert_eq!((stats.loaded, stats.failed), (1, 0));
        assert_eq!(
            stats.extends_unresolved, 0,
            "o elo pra tsconfig.base.json tem que resolver, não contar como quebrado"
        );
        let e = idx.for_importer("app/a.ts").expect("entry");
        assert_eq!(
            e.paths,
            vec![("@base/*".to_string(), vec!["b/*".to_string()])]
        );
    }
}
