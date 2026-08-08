//! Path-resolution de imports: dado o texto cru de um import (`source`) e o
//! importer que o contém, decide para qual arquivo do repositório ele
//! aponta — por linguagem, com uma cadeia de estratégias (primeira que
//! resolve vence). Não monta bindings nem grafo de imports (Task 6,
//! futura) — só a decisão "esse `source` cru aponta pra qual índice em
//! `files`" (ou não resolve). Puramente algorítmico: `FileSetIndex` é um
//! índice sintético de nomes de arquivo (`rel_path`, mesma convenção de
//! `ScannedFile::rel_path` — separador `/`, relativo à raiz do repo), sem
//! tocar disco.
//!
//! **Contrato de entrada do parâmetro `source` — NÃO é `ImportFact::source`
//! (`parse.rs`) direto para todas as linguagens.** Python e TS/JS: passe
//! `ImportFact::source` sem alteração (já é o caminho completo do módulo).
//! **Rust: `ImportFact::source` exclui o último segmento do path** — `use
//! a::b::C;` produz `ImportFact { source: "a::b", names: [{name: "C"}] }`
//! (sempre no máximo 1 `ImportedName` por fato Rust — ver
//! `rust_import_vectors` em `parse.rs`). Quem chama `resolve_import_path`
//! para Rust precisa **reconstruir o path completo antes de chamar**:
//! `format!("{}::{}", fact.source, fact.names[0].name)` quando `names` não
//! é vazio; quando `names` é vazio (só acontece em `ImportKind::Wildcard`,
//! `use a::*;`), `fact.source` já é o caminho completo, sem reconstrução.
//! Chamar com `fact.source` puro para Rust (pulando essa reconstrução)
//! resolve sistematicamente um segmento curto demais — pegadinha para a
//! Task 6, que materializa bindings a partir daqui.
//!
//! Oráculo: `import-resolvers/{resolver-factory.ts,configs/python.ts,
//! configs/typescript-javascript.ts,configs/rust.ts,standard.ts}`.
//!
//! Desvio do SP3 REVOGADO para esta fatia (2026-08-07): `tsconfig paths` e
//! `baseUrl` passam a ser resolvidos para TS/TSX/JS, via `TsconfigIndex`
//! recebido como parâmetro. O índice é montado em `imports::tsconfig` (a
//! única peça que toca disco) — este módulo continua puramente algorítmico.
//! Um bare specifier que não casa nenhum alias, ou cujo alvo não existe no
//! índice de arquivos, continua `HandledUnresolved` (node_modules, stdlib).

use crate::imports::tsconfig::TsconfigIndex;
use crate::languages::Lang;
use hashbrown::HashMap;

/// Resultado de uma tentativa de path-resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathResolution {
    /// Resolvido — índice em `files` (mesma ordem passada a `FileSetIndex::new`).
    Resolved(usize),
    /// Padrão reconhecido (relativo/`crate::`/`super::`/`self::`/absoluto
    /// por proximidade), mas sem arquivo correspondente no índice — stdlib,
    /// 3rd-party (node_modules/crate externo) ou tsconfig alias sem alvo no
    /// índice de arquivos (desvio documentado acima).
    HandledUnresolved,
    /// Entrada degenerada que não corresponde a nenhum padrão reconhecido
    /// (ex.: `source` vazio) — distinto de `HandledUnresolved`.
    Unhandled,
}

/// Índice sintético de nomes de arquivo do repositório, usado pela cadeia de
/// estratégias de `resolve_import_path`. Não toca disco — só mantém as
/// `rel_path` (convenção de `ScannedFile::rel_path`: separador `/`, relativo
/// à raiz) e dois lookups derivados:
/// - exato: specifier já com nome/extensão completos (Python `__init__.py`,
///   Rust `mod.rs`, TS/JS quando o specifier já traz extensão explícita);
/// - por "stem" (caminho sem a extensão do arquivo): usado pela cadeia TS/JS
///   para escolher entre extensões candidatas na ordem certa (`.ts` antes de
///   `.tsx` antes de `.js`) sem tentar cada uma às cegas via lookup exato.
pub struct FileSetIndex {
    rel_paths: Vec<String>,
    by_rel_path: HashMap<String, usize>,
    by_stem: HashMap<String, Vec<usize>>,
}

impl FileSetIndex {
    pub fn new<S: Into<String>>(rel_paths: impl IntoIterator<Item = S>) -> Self {
        let rel_paths: Vec<String> = rel_paths.into_iter().map(Into::into).collect();
        let mut by_rel_path = HashMap::with_capacity(rel_paths.len());
        let mut by_stem: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, p) in rel_paths.iter().enumerate() {
            by_rel_path.insert(p.clone(), i);
            by_stem.entry(stem_of(p)).or_default().push(i);
        }
        Self {
            rel_paths,
            by_rel_path,
            by_stem,
        }
    }

    fn exact(&self, rel_path: &str) -> Option<usize> {
        self.by_rel_path.get(rel_path).copied()
    }

    fn by_stem(&self, stem: &str) -> &[usize] {
        self.by_stem.get(stem).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Extensão (sem o `.`) do arquivo em `idx`, ou `""` se não houver.
    fn extension_of(&self, idx: usize) -> &str {
        let p = &self.rel_paths[idx];
        let filename_start = p.rfind('/').map(|i| i + 1).unwrap_or(0);
        let filename = &p[filename_start..];
        filename
            .rfind('.')
            .map(|i| &filename[i + 1..])
            .unwrap_or("")
    }
}

/// Caminho sem a extensão do arquivo (só a extensão do NOME do arquivo — um
/// `.` dentro de um componente de diretório não conta, embora essa entrada
/// não ocorra nas 5 linguagens suportadas).
fn stem_of(rel_path: &str) -> String {
    let filename_start = rel_path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let filename = &rel_path[filename_start..];
    match filename.rfind('.') {
        Some(dot) => rel_path[..filename_start + dot].to_string(),
        None => rel_path.to_string(),
    }
}

/// Diretório-pai de `rel_path` (`""` se `rel_path` já está na raiz).
fn dirname(rel_path: &str) -> &str {
    match rel_path.rfind('/') {
        Some(i) => &rel_path[..i],
        None => "",
    }
}

/// Junta `dir` (pode ser `""` == raiz) com `name`, com `/` só quando `dir`
/// não é vazio (evita `"/name"` espúrio na raiz).
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Decide para qual arquivo (índice em `files`) o `source` cru de um import
/// aponta, por linguagem. Ponto único de despacho — cada estratégia abaixo
/// só entende o formato de `source` da própria família de linguagens (ver
/// módulo doc). `source` vazio nunca corresponde a padrão nenhum, em
/// nenhuma linguagem — `Unhandled` incondicional (guarda comum, evita que
/// cada estratégia precisa repetir a checagem).
///
/// **`source` NÃO é `ImportFact::source` direto para Rust** — para essa
/// linguagem, quem chama precisa reconstruir o path completo primeiro
/// (contrato detalhado no doc do módulo, no topo deste arquivo).
pub fn resolve_import_path(
    lang: Lang,
    importer_rel: &str,
    source: &str,
    files: &FileSetIndex,
    tsconfigs: &TsconfigIndex,
) -> PathResolution {
    if source.is_empty() {
        return PathResolution::Unhandled;
    }
    match lang {
        Lang::Python => resolve_python(importer_rel, source, files),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            resolve_ts_js(importer_rel, source, files, tsconfigs)
        }
        Lang::Rust => resolve_rust(importer_rel, source, files),
    }
}

// ---------------------------------------------------------------------
// Python — PEP 328.
// ---------------------------------------------------------------------

/// `.mod` / `..pkg.mod` (relativo) ou `pkg.mod` (absoluto, busca por
/// proximidade do importer até a raiz). Ver módulo doc para a semântica
/// completa (documentada também no brief da Task 5).
fn resolve_python(importer_rel: &str, source: &str, files: &FileSetIndex) -> PathResolution {
    if let Some(after_first_dot) = source.strip_prefix('.') {
        return resolve_python_relative(importer_rel, after_first_dot, files);
    }
    resolve_python_absolute(importer_rel, source, files)
}

fn resolve_python_relative(
    importer_rel: &str,
    after_first_dot: &str,
    files: &FileSetIndex,
) -> PathResolution {
    // `dots` conta o primeiro ponto (já consumido por `strip_prefix`) mais
    // quantos pontos extras abrem `after_first_dot`; 1 ponto = pacote do
    // próprio importer (0 subidas extras); cada ponto adicional sobe mais um
    // nível de pacote (PEP 328).
    let extra_dots = after_first_dot.chars().take_while(|&c| c == '.').count();
    let dots = extra_dots + 1;
    let rest = &after_first_dot[extra_dots..];
    let mut dir = dirname(importer_rel).to_string();
    for _ in 0..dots.saturating_sub(1) {
        dir = dirname(&dir).to_string();
    }
    if rest.is_empty() {
        // `from . import x` / `from .. import x` — alvo é o próprio pacote.
        return match files.exact(&join(&dir, "__init__.py")) {
            Some(i) => PathResolution::Resolved(i),
            None => PathResolution::HandledUnresolved,
        };
    }
    let rest_path = rest.replace('.', "/");
    if let Some(i) = files.exact(&join(&dir, &format!("{rest_path}.py"))) {
        return PathResolution::Resolved(i);
    }
    if let Some(i) = files.exact(&join(&dir, &format!("{rest_path}/__init__.py"))) {
        return PathResolution::Resolved(i);
    }
    PathResolution::HandledUnresolved
}

fn resolve_python_absolute(
    importer_rel: &str,
    source: &str,
    files: &FileSetIndex,
) -> PathResolution {
    let rest_path = source.replace('.', "/");
    let mut level = dirname(importer_rel).to_string();
    loop {
        if let Some(i) = files.exact(&join(&level, &format!("{rest_path}.py"))) {
            return PathResolution::Resolved(i);
        }
        if let Some(i) = files.exact(&join(&level, &format!("{rest_path}/__init__.py"))) {
            return PathResolution::Resolved(i);
        }
        if level.is_empty() {
            break;
        }
        level = dirname(&level).to_string();
    }
    // Não achou do importer até a raiz — stdlib/3rd-party (fora do índice).
    PathResolution::HandledUnresolved
}

// ---------------------------------------------------------------------
// TypeScript/Tsx/JavaScript — resolução "standard" (extensões + index.*).
// ---------------------------------------------------------------------

const TS_JS_EXTS: [&str; 3] = ["ts", "tsx", "js"];

/// Dado um caminho-base já montado (sem extensão, ou com extensão explícita),
/// tenta a cadeia de candidatos TS/JS: exato → NodeNext → por stem → `/index`.
/// Compartilhado pelo caminho relativo e pelo de alias de tsconfig.
fn resolve_ts_js_base(base: &str, files: &FileSetIndex) -> Option<usize> {
    // Specifier já com extensão explícita (ex. `./legacy.js`) — tentativa
    // literal antes da cadeia de candidatos por stem.
    if let Some(i) = files.exact(base) {
        return Some(i);
    }
    // NodeNext/ESM (hotfix 2026-07-11): specifier com `.js`/`.mjs`/`.cjs`
    // referencia o arquivo EMITIDO; o fonte no repo é `.ts`/`.tsx`/`.mts`/
    // `.cts` (padrão de TODOS os imports internos do GitNexus — sem isto,
    // `./x.js` caía em HandledUnresolved porque `by_stem("dir/x.js")` nunca
    // casa com a chave `"dir/x"`). O lookup exato acima continua vencendo
    // quando o `.js` literal existe.
    if let Some((stem, exts)) = nodenext_stem(base) {
        if let Some(i) = first_by_ext(files.by_stem(&stem), files, exts) {
            return Some(i);
        }
    }
    if let Some(i) = first_by_ext(files.by_stem(base), files, &TS_JS_EXTS) {
        return Some(i);
    }
    let index_stem = format!("{base}/index");
    first_by_ext(files.by_stem(&index_stem), files, &TS_JS_EXTS)
}

/// Relativo (`./m`, `../a/m`) → tenta, nesta ordem: literal exato (specifier
/// já com extensão, ex. `./legacy.js`), `m.ts`, `m.tsx`, `m.js`, `m/index.ts`,
/// `m/index.tsx`, `m/index.js`. Specifier sem `./`/`../` (bare): antes de
/// desistir, tenta os aliases do tsconfig mais próximo do importer (desvio do
/// SP3 revogado para esta fatia — ver doc do módulo); sem alias casado, é
/// pacote de node_modules e vira `HandledUnresolved`.
fn resolve_ts_js(
    importer_rel: &str,
    source: &str,
    files: &FileSetIndex,
    tsconfigs: &TsconfigIndex,
) -> PathResolution {
    if source.starts_with("./") || source.starts_with("../") {
        let Some(base) = join_relative(dirname(importer_rel), source) else {
            return PathResolution::HandledUnresolved;
        };
        return match resolve_ts_js_base(&base, files) {
            Some(i) => PathResolution::Resolved(i),
            None => PathResolution::HandledUnresolved,
        };
    }
    // Bare specifier: antes de desistir, tenta os aliases do tsconfig mais
    // próximo do importer (desvio do SP3 revogado para esta fatia — ver doc
    // do módulo). Absolutos (`/...`) não são cobertos, como antes.
    if !source.starts_with('/') {
        if let Some(i) = resolve_via_tsconfig(importer_rel, source, files, tsconfigs) {
            return PathResolution::Resolved(i);
        }
    }
    PathResolution::HandledUnresolved
}

/// Resolve um bare specifier pelos `paths`/`baseUrl` do tsconfig mais próximo
/// do importer. PURA: recebe o índice já carregado, não toca disco.
///
/// Ordem dos patterns: por ESPECIFICIDADE, não por ordem de declaração nem
/// alfabética (ver doc de `TsconfigEntry::paths`) — pattern exato (sem `*`)
/// sempre vence; entre os com `*`, vence o de PREFIXO MAIS LONGO. Dentro de
/// um pattern casado, os alvos são tentados na ordem declarada — o PRIMEIRO
/// que resolve vence (fidelidade ao oráculo). Sem pattern casado: `baseUrl`
/// mais o specifier cru, que cobre `"components/X"` sem alias declarado.
fn resolve_via_tsconfig(
    importer_rel: &str,
    source: &str,
    files: &FileSetIndex,
    tsconfigs: &TsconfigIndex,
) -> Option<usize> {
    let entry = tsconfigs.for_importer(importer_rel)?;
    let repo_root = tsconfigs.repo_root();
    // Alvos de `paths` são relativos a `baseUrl` quando declarado; sem
    // `baseUrl` em NENHUM config da cadeia `extends`, caem para o diretório
    // do config que declarou o `paths` efetivo — nunca a raiz do repo crua
    // (Important #1 da revisão final: TS 4.1+ permite `paths` sem
    // `baseUrl`, resolvido relativo ao próprio tsconfig).
    let paths_base = entry.base_dir.as_deref().or(entry.paths_dir.as_deref());

    let mut casados: Vec<(usize, &str, &Vec<String>)> = entry
        .paths
        .iter()
        .filter_map(|(pattern, alvos)| {
            casa_pattern(pattern, source).map(|resto| (pattern_specificity(pattern), resto, alvos))
        })
        .collect();
    // Maior especificidade primeiro; empates preservam a ordem original
    // (`sort_by_key` é estável) — a spec do TS não define desempate aqui.
    casados.sort_by_key(|(especificidade, _, _)| std::cmp::Reverse(*especificidade));

    for (_, resto, alvos) in casados {
        for alvo in alvos {
            let expandido = alvo.replacen('*', resto, 1);
            // M2 da revisão final: um alvo que não converte pra um caminho
            // dentro da raiz (`..` além dela, ou base fora da raiz) só é
            // PULADO — não aborta os patterns/alvos restantes.
            let Some(base) = tsconfig_target_base(paths_base, &expandido, repo_root) else {
                continue;
            };
            if let Some(i) = resolve_ts_js_base(&base, files) {
                return Some(i);
            }
        }
    }
    // Sem pattern casado: `baseUrl` + specifier cru (`"components/X"`). Exige
    // `baseUrl` explícito de verdade — `paths_dir` não cobre este ramo (só
    // entra em jogo quando um pattern de `paths` casou).
    let base = tsconfig_target_base(entry.base_dir.as_deref(), source, repo_root)?;
    resolve_ts_js_base(&base, files)
}

/// Ordena patterns de `paths` por especificidade (regra real do TypeScript):
/// pattern exato (sem `*`) é o mais específico possível (`usize::MAX`);
/// entre os com `*`, quanto mais longo o prefixo antes dele, mais
/// específico.
fn pattern_specificity(pattern: &str) -> usize {
    match pattern.split_once('*') {
        Some((prefixo, _)) => prefixo.len(),
        None => usize::MAX,
    }
}

/// Converte um diretório-base ABSOLUTO (`baseUrl` ou o dir do config que
/// declarou `paths`) mais um alvo relativo (pode ter `./`/`../`, ou vir sem
/// prefixo) para a convenção de `FileSetIndex` (relativo à raiz do repo,
/// `/`), normalizando `.`/`..` por segmento em vez de colar textualmente
/// (M1 da revisão final). `None` quando `dir_abs` está ausente, está fora da
/// raiz do repo, ou o alvo tenta `..` além dela — o chamador decide se isso
/// aborta ou só pula o alvo (M2).
fn tsconfig_target_base(
    dir_abs: Option<&std::path::Path>,
    target: &str,
    repo_root: &std::path::Path,
) -> Option<String> {
    let dir_rel = rel_from_root(dir_abs?, repo_root)?;
    join_relative(&dir_rel, target)
}

/// Caminho absoluto → convenção de `FileSetIndex` (relativo à raiz, `/`).
fn rel_from_root(abs: &std::path::Path, repo_root: &std::path::Path) -> Option<String> {
    Some(
        abs.strip_prefix(repo_root)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/"),
    )
}

/// Se `source` casa `pattern`, devolve o trecho que o `*` capturou (string
/// vazia para pattern exato, sem `*`). `None` quando não casa.
fn casa_pattern<'a>(pattern: &str, source: &'a str) -> Option<&'a str> {
    match pattern.split_once('*') {
        Some((pre, pos)) => {
            let meio = source.strip_prefix(pre)?;
            let meio = if pos.is_empty() {
                meio
            } else {
                meio.strip_suffix(pos)?
            };
            Some(meio)
        }
        None => (pattern == source).then_some(""),
    }
}

/// Se `base` termina em `.js`/`.mjs`/`.cjs`, devolve o stem sem a extensão e
/// a cadeia de extensões-fonte candidatas na ordem NodeNext (`.mjs`→`.mts`,
/// `.cjs`→`.cts`, ambas caindo para a cadeia normal). `None` para qualquer
/// outra extensão (inclusive `.ts` explícito, raro e já coberto pelo exato).
fn nodenext_stem(base: &str) -> Option<(String, &'static [&'static str])> {
    const FROM_JS: &[&str] = &["ts", "tsx", "js"];
    const FROM_MJS: &[&str] = &["mts", "ts", "tsx", "mjs", "js"];
    const FROM_CJS: &[&str] = &["cts", "ts", "tsx", "cjs", "js"];
    let (stem, exts) = if let Some(s) = base.strip_suffix(".js") {
        (s, FROM_JS)
    } else if let Some(s) = base.strip_suffix(".mjs") {
        (s, FROM_MJS)
    } else if let Some(s) = base.strip_suffix(".cjs") {
        (s, FROM_CJS)
    } else {
        return None;
    };
    Some((stem.to_string(), exts))
}

/// Primeiro índice em `idxs` cuja extensão bate com a primeira entrada de
/// `exts` que tiver algum candidato (ordem de prioridade load-bearing).
fn first_by_ext(idxs: &[usize], files: &FileSetIndex, exts: &[&str]) -> Option<usize> {
    exts.iter().find_map(|ext| {
        idxs.iter()
            .copied()
            .find(|&i| files.extension_of(i) == *ext)
    })
}

/// Junta `base_dir` (pode ser `""`) com um specifier relativo (`./`/`../`
/// repetido, ou segmentos simples sem prefixo), normalizando `.`/`..` por
/// segmento. `None` se `..` tentar subir além da raiz. Compartilhada por dois
/// chamadores com a mesma regra de normalização: o caminho relativo de
/// import (`./`/`../`) — onde `..` além da raiz vira `HandledUnresolved` no
/// chamador, não `Unhandled` (a forma É reconhecida, só não produz destino)
/// — e `tsconfig_target_base`, para os alvos de `paths`/`baseUrl` do
/// tsconfig (M1 da revisão final).
fn join_relative(base_dir: &str, spec: &str) -> Option<String> {
    let mut segments: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').collect()
    };
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            other => segments.push(other),
        }
    }
    Some(segments.join("/"))
}

// ---------------------------------------------------------------------
// Rust — `use` agrupado/scoped + padrão de crate.
// ---------------------------------------------------------------------

/// Raiz convencional do crate (layout padrão do Cargo) — usada só por
/// `crate::...`; caminhos externos (outro crate) nunca a usam.
const CRATE_ROOT: &str = "src";

/// `crate::a::b` → `src/a/b.rs` | `src/a/b/mod.rs`; `super::x` relativo ao
/// módulo do importer; `self::x` idem; caminho externo (crate de terceiros)
/// ⇒ `HandledUnresolved`.
fn resolve_rust(importer_rel: &str, source: &str, files: &FileSetIndex) -> PathResolution {
    if let Some(rest) = source.strip_prefix("crate::") {
        return resolve_rust_module_path(CRATE_ROOT, rest, files);
    }
    if source == "crate" {
        return resolve_rust_module_path(CRATE_ROOT, "", files);
    }
    let module_dir = rust_module_dir(importer_rel);
    if let Some(rest) = source.strip_prefix("self::") {
        return resolve_rust_module_path(&module_dir, rest, files);
    }
    if source == "self" {
        return resolve_rust_module_path(&module_dir, "", files);
    }
    if let Some(rest) = source.strip_prefix("super::") {
        return resolve_rust_module_path(dirname(&module_dir), rest, files);
    }
    if source == "super" {
        return resolve_rust_module_path(dirname(&module_dir), "", files);
    }
    // Sem prefixo `crate`/`self`/`super` — caminho de outro crate (workspace
    // ou terceiros), fora do índice por definição.
    PathResolution::HandledUnresolved
}

/// Diretório-módulo "próprio" do importer, usado como base de `self::`/
/// `super::`. Arquivos-pacote (`mod.rs`/`lib.rs`/`main.rs`) já hospedam seus
/// filhos no próprio diretório; um módulo-folha (`b.rs`) hospeda os seus
/// (quando existem, via `mod x;` interno) num diretório homônimo
/// (`a/b/...`) ao lado do próprio arquivo — layout padrão desde a edição
/// 2018, sem exigir `mod.rs`.
fn rust_module_dir(importer_rel: &str) -> String {
    let dir = dirname(importer_rel);
    let filename = &importer_rel[dir.len() + usize::from(!dir.is_empty())..];
    match filename {
        "mod.rs" | "lib.rs" | "main.rs" => dir.to_string(),
        other => {
            let stem = other.strip_suffix(".rs").unwrap_or(other);
            join(dir, stem)
        }
    }
}

fn resolve_rust_module_path(root: &str, rest: &str, files: &FileSetIndex) -> PathResolution {
    if rest.is_empty() {
        // `use crate;` / `use self;` / `use super;` — aponta pro próprio
        // arquivo-módulo raiz de `root`. Caso degenerado, não coberto pela
        // matriz do brief, mas inofensivo de suportar.
        for candidate in ["mod.rs", "lib.rs", "main.rs"] {
            if let Some(i) = files.exact(&join(root, candidate)) {
                return PathResolution::Resolved(i);
            }
        }
        return PathResolution::HandledUnresolved;
    }
    let rel = rest.replace("::", "/");
    if let Some(i) = files.exact(&format!("{}.rs", join(root, &rel))) {
        return PathResolution::Resolved(i);
    }
    if let Some(i) = files.exact(&join(root, &format!("{rel}/mod.rs"))) {
        return PathResolution::Resolved(i);
    }
    PathResolution::HandledUnresolved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(paths: &[&str]) -> FileSetIndex {
        FileSetIndex::new(paths.iter().map(|s| s.to_string()))
    }

    fn pos(paths: &[&str], needle: &str) -> usize {
        paths
            .iter()
            .position(|p| *p == needle)
            .expect("needle presente na fixture")
    }

    // -------------------- Python --------------------

    #[test]
    fn python_relative_single_dot_resolves_sibling_module() {
        let files = ["pkg/sub/mod_a.py", "pkg/sub/mod_b.py"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Python,
            "pkg/sub/mod_a.py",
            ".mod_b",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "pkg/sub/mod_b.py"))
        );
    }

    #[test]
    fn python_relative_bare_two_dots_resolves_parent_package_init() {
        let files = ["pkg/sub/mod_a.py", "pkg/__init__.py"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Python,
            "pkg/sub/mod_a.py",
            "..",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "pkg/__init__.py"))
        );
    }

    #[test]
    fn python_relative_two_dots_with_name_resolves_parent_sibling_package() {
        let files = ["pkg/sub/mod_a.py", "pkg/other_pkg/mod_c/__init__.py"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Python,
            "pkg/sub/mod_a.py",
            "..other_pkg.mod_c",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "pkg/other_pkg/mod_c/__init__.py"))
        );
    }

    #[test]
    fn python_absolute_resolves_by_proximity_up_to_root() {
        let files = ["pkg/sub/deep/mod_a.py", "pkg/util.py"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Python,
            "pkg/sub/deep/mod_a.py",
            "pkg.util",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "pkg/util.py")));
    }

    #[test]
    fn python_absolute_not_found_is_handled_unresolved() {
        let files = ["pkg/mod_a.py"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Python,
            "pkg/mod_a.py",
            "os.path",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::HandledUnresolved);
    }

    // -------------------- TS/JS --------------------

    #[test]
    fn ts_relative_prefers_ts_over_tsx_when_both_exist() {
        let files = ["src/app.ts", "src/util.ts", "src/util.tsx"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./util",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/util.ts")));
    }

    #[test]
    fn ts_relative_falls_back_to_tsx_when_ts_absent() {
        let files = ["src/app.ts", "src/comp.tsx"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./comp",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/comp.tsx")));
    }

    #[test]
    fn ts_relative_resolves_index_style_when_no_direct_file() {
        let files = ["src/app.ts", "src/widgets/index.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./widgets",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "src/widgets/index.ts"))
        );
    }

    #[test]
    fn ts_bare_specifier_is_handled_unresolved() {
        let files = ["src/app.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::JavaScript,
            "src/app.ts",
            "lodash",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::HandledUnresolved);
    }

    #[test]
    fn ts_tsconfig_alias_like_bare_specifier_is_handled_unresolved() {
        // Sem `TsconfigIndex` carregado (empty), um bare specifier com a
        // CARA de alias (`@app/...`) cai no mesmo bucket de node_modules —
        // a resolução de alias real é coberta pelos testes da seção
        // "tsconfig alias" abaixo, com um índice populado.
        let files = ["src/app.ts", "src/utils/thing.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "@app/utils/thing",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::HandledUnresolved);
    }

    #[test]
    fn ts_relative_explicit_extension_resolves_literal_file() {
        let files = ["src/app.ts", "src/legacy.js"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./legacy.js",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/legacy.js")));
    }

    #[test]
    fn ts_nodenext_js_specifier_resolves_to_ts_source() {
        // Hotfix 2026-07-11: ESM/NodeNext — o import escreve `.js` mas o
        // arquivo no repo é `.ts` (padrão do GitNexus inteiro). Antes do fix
        // isto caía em HandledUnresolved (o by_stem só conhece "src/core").
        let files = ["src/app.ts", "src/core.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./core.js",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/core.ts")));
    }

    #[test]
    fn ts_nodenext_literal_js_still_wins_over_ts_sibling() {
        // Arquivo `.js` REAL continua vencendo (lookup exato roda antes do
        // fallback NodeNext).
        let files = ["src/app.ts", "src/dual.js", "src/dual.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./dual.js",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/dual.js")));
    }

    #[test]
    fn ts_nodenext_mjs_cjs_map_to_mts_cts_and_ts() {
        // `.mjs`→(`.mts`, `.ts`…) e `.cjs`→(`.cts`, `.ts`…) — mapeamento
        // NodeNext completo; na prática os repos alvo usam `.js`→`.ts`.
        let files = [
            "src/app.ts",
            "src/esm.mts",
            "src/legacy.cts",
            "src/plain.ts",
        ];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./esm.mjs",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/esm.mts")));
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./legacy.cjs",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/legacy.cts")));
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./plain.cjs",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/plain.ts")));
    }

    #[test]
    fn ts_nodenext_without_candidate_stays_handled_unresolved() {
        let files = ["src/app.ts"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::TypeScript,
            "src/app.ts",
            "./ghost.js",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::HandledUnresolved);
    }

    // -------------------- Rust --------------------

    #[test]
    fn rust_crate_path_resolves_rs_file() {
        let files = ["src/lib.rs", "src/a/b.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/lib.rs",
            "crate::a::b",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/a/b.rs")));
    }

    #[test]
    fn rust_crate_path_resolves_mod_rs_when_rs_file_absent() {
        let files = ["src/lib.rs", "src/a/b/mod.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/lib.rs",
            "crate::a::b",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/a/b/mod.rs")));
    }

    #[test]
    fn rust_super_resolves_relative_to_importer_module() {
        let files = ["src/a/b.rs", "src/a/sibling.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/a/b.rs",
            "super::sibling",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "src/a/sibling.rs"))
        );
    }

    #[test]
    fn rust_self_resolves_relative_to_importer_own_submodule_dir() {
        let files = ["src/a/b.rs", "src/a/b/inner.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/a/b.rs",
            "self::inner",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(
            got,
            PathResolution::Resolved(pos(&files, "src/a/b/inner.rs"))
        );
    }

    #[test]
    fn rust_self_from_mod_rs_resolves_within_same_directory() {
        // `mod.rs` já hospeda seus filhos no próprio diretório (diferente
        // de um módulo-folha `b.rs`, que usa `b/` homônimo) — ver
        // `rust_module_dir`.
        let files = ["src/a/mod.rs", "src/a/x.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/a/mod.rs",
            "self::x",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::Resolved(pos(&files, "src/a/x.rs")));
    }

    #[test]
    fn rust_external_crate_is_handled_unresolved() {
        let files = ["src/lib.rs"];
        let idx = index(&files);
        let got = resolve_import_path(
            Lang::Rust,
            "src/lib.rs",
            "serde::Deserialize",
            &idx,
            &TsconfigIndex::empty(),
        );
        assert_eq!(got, PathResolution::HandledUnresolved);
    }

    // -------------------- cross-cutting --------------------

    #[test]
    fn empty_source_is_unhandled_regardless_of_language() {
        let files = ["src/app.ts"];
        let idx = index(&files);
        for lang in [Lang::Python, Lang::TypeScript, Lang::JavaScript, Lang::Rust] {
            assert_eq!(
                resolve_import_path(lang, "src/app.ts", "", &idx, &TsconfigIndex::empty()),
                PathResolution::Unhandled,
                "{lang:?} deveria tratar source vazio como Unhandled"
            );
        }
    }

    // -------------------- tsconfig alias --------------------

    fn idx_com_alias() -> crate::imports::tsconfig::TsconfigIndex {
        // Índice montado na mão, SEM disco (contrato deste módulo), na forma
        // que o loader produz: `base_dir` absoluto e patterns na ordem de
        // declaração. Raiz fictícia `/repo`, `baseUrl` = `src`.
        use crate::imports::tsconfig::{TsconfigEntry, TsconfigIndex};
        TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                String::new(),
                TsconfigEntry {
                    base_dir: Some(std::path::PathBuf::from("/repo/src")),
                    paths_dir: None,
                    paths: vec![
                        ("@c/*".to_string(), vec!["components/*".to_string()]),
                        (
                            "@multi/*".to_string(),
                            vec!["nao-existe/*".to_string(), "real/*".to_string()],
                        ),
                        ("@exato".to_string(), vec!["exato/alvo.ts".to_string()]),
                    ],
                },
            )],
        )
    }

    #[test]
    fn alias_resolve_para_o_arquivo_real() {
        let files = FileSetIndex::new(vec!["src/components/Botao.tsx", "src/app.tsx"]);
        assert_eq!(
            resolve_import_path(
                Lang::Tsx,
                "src/app.tsx",
                "@c/Botao",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn alias_com_multiplos_alvos_primeiro_que_resolve_vence() {
        let files = FileSetIndex::new(vec!["src/real/X.ts", "src/app.ts"]);
        assert_eq!(
            resolve_import_path(
                Lang::TypeScript,
                "src/app.ts",
                "@multi/X",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn alias_exato_sem_estrela() {
        let files = FileSetIndex::new(vec!["src/exato/alvo.ts", "src/app.ts"]);
        assert_eq!(
            resolve_import_path(
                Lang::TypeScript,
                "src/app.ts",
                "@exato",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn base_url_sem_pattern_casado() {
        // "components/Botao" nao casa nenhum pattern, mas resolve por baseUrl.
        let files = FileSetIndex::new(vec!["src/components/Botao.tsx", "src/app.tsx"]);
        assert_eq!(
            resolve_import_path(
                Lang::Tsx,
                "src/app.tsx",
                "components/Botao",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn alias_para_diretorio_resolve_index() {
        let files = FileSetIndex::new(vec!["src/components/Card/index.tsx", "src/app.tsx"]);
        assert_eq!(
            resolve_import_path(
                Lang::Tsx,
                "src/app.tsx",
                "@c/Card",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn bare_de_node_modules_continua_handled_unresolved() {
        let files = FileSetIndex::new(vec!["src/app.tsx"]);
        assert_eq!(
            resolve_import_path(Lang::Tsx, "src/app.tsx", "react", &files, &idx_com_alias()),
            PathResolution::HandledUnresolved
        );
    }

    #[test]
    fn relativo_ignora_o_indice_de_alias() {
        // Caminho relativo nunca consulta tsconfig — comportamento intacto.
        let files = FileSetIndex::new(vec!["src/util.ts", "src/app.ts"]);
        assert_eq!(
            resolve_import_path(
                Lang::TypeScript,
                "src/app.ts",
                "./util",
                &files,
                &idx_com_alias()
            ),
            PathResolution::Resolved(0)
        );
    }

    #[test]
    fn indice_vazio_preserva_o_comportamento_antigo() {
        use crate::imports::tsconfig::TsconfigIndex;
        let files = FileSetIndex::new(vec!["src/components/Botao.tsx", "src/app.tsx"]);
        assert_eq!(
            resolve_import_path(
                Lang::Tsx,
                "src/app.tsx",
                "@c/Botao",
                &files,
                &TsconfigIndex::empty()
            ),
            PathResolution::HandledUnresolved
        );
    }

    // -------------------- tsconfig alias — achados da revisão final --------------------
    //
    // Fixtures NOVAS (não reaproveitam `idx_com_alias()`, que só constrói
    // entries com `base_dir: Some(...)` — foi essa lacuna que deixou o
    // Important #1 passar despercebido).

    #[test]
    fn alias_sem_base_url_resolve_relativo_ao_diretorio_do_config() {
        // Important #1: tsconfig em `apps/web`, SEM `baseUrl`,
        // "paths":{"@/*":["src/*"]}. O alvo tem que resolver para
        // `apps/web/src/lib/api.ts` (relativo ao dir do CONFIG), nunca para
        // `src/lib/api.ts` (relativo à raiz do repo) — o arquivo ERRADO que
        // o bug escolhia. Os dois arquivos existem no índice para que o
        // teste falhe pelo motivo certo se a resolução errar o alvo.
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec![
            "apps/web/src/lib/api.ts", // alvo CORRETO
            "src/lib/api.ts",          // alvo ERRADO que o bug escolhia
            "apps/web/src/page.tsx",
        ]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                "apps/web".to_string(),
                TsconfigEntry {
                    base_dir: None,
                    paths_dir: Some(std::path::PathBuf::from("/repo/apps/web")),
                    paths: vec![("@/*".to_string(), vec!["src/*".to_string()])],
                },
            )],
        );
        let got = resolve_import_path(
            Lang::TypeScript,
            "apps/web/src/page.tsx",
            "@/lib/api",
            &files,
            &idx,
        );
        assert_eq!(got, PathResolution::Resolved(0));
    }

    #[test]
    fn alias_sem_base_url_com_prefixo_ponto_barra_resolve_estilo_next_js() {
        // Important #1, segunda face: `create-next-app` gera
        // "paths":{"@/*":["./src/*"]} sem `baseUrl` — a forma de repositório
        // React mais comum hoje. Alvo prefixado por `./` tem que resolver
        // igual ao sem prefixo.
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec!["apps/web/src/lib/api.ts", "apps/web/src/page.tsx"]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                "apps/web".to_string(),
                TsconfigEntry {
                    base_dir: None,
                    paths_dir: Some(std::path::PathBuf::from("/repo/apps/web")),
                    paths: vec![("@/*".to_string(), vec!["./src/*".to_string()])],
                },
            )],
        );
        let got = resolve_import_path(
            Lang::TypeScript,
            "apps/web/src/page.tsx",
            "@/lib/api",
            &files,
            &idx,
        );
        assert_eq!(got, PathResolution::Resolved(0));
    }

    #[test]
    fn alias_pattern_mais_especifico_vence_independente_da_ordem_de_declaracao() {
        // Important #2: patterns não são tentados por ordem de declaração
        // nem alfabética — vence o de PREFIXO MAIS LONGO. Fixture declara o
        // pattern curto (`@*`) ANTES do longo (`@zed/*`) de propósito: se o
        // código caísse em "primeiro que casa, na ordem do Vec" (bug de
        // ordem de declaração) OU em ordem alfabética (bug real do
        // `BTreeMap` sem `preserve_order` em produção), "@*" venceria —
        // errado. Os dois alvos existem no índice — o de "@*" é
        // "a/zed/thing.ts" (captura o resto INTEIRO após o "@", não só
        // "thing": `casa_pattern("@*", "@zed/thing")` devolve "zed/thing").
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec!["a/zed/thing.ts", "z/thing.ts"]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                String::new(),
                TsconfigEntry {
                    base_dir: Some(std::path::PathBuf::from("/repo")),
                    paths_dir: Some(std::path::PathBuf::from("/repo")),
                    paths: vec![
                        ("@*".to_string(), vec!["a/*".to_string()]),
                        ("@zed/*".to_string(), vec!["z/*".to_string()]),
                    ],
                },
            )],
        );
        let got = resolve_import_path(Lang::TypeScript, "app.ts", "@zed/thing", &files, &idx);
        assert_eq!(got, PathResolution::Resolved(1));
    }

    #[test]
    fn alias_pattern_exato_vence_pattern_com_estrela_que_tambem_casa() {
        // Important #2: pattern exato (sem `*`) tem prioridade máxima —
        // mesmo que um pattern com `*` também casasse o mesmo source.
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec!["exact-target.ts", "star-target.ts"]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                String::new(),
                TsconfigEntry {
                    base_dir: Some(std::path::PathBuf::from("/repo")),
                    paths_dir: Some(std::path::PathBuf::from("/repo")),
                    paths: vec![
                        ("@*".to_string(), vec!["star-target".to_string()]),
                        ("@lib".to_string(), vec!["exact-target".to_string()]),
                    ],
                },
            )],
        );
        let got = resolve_import_path(Lang::TypeScript, "app.ts", "@lib", &files, &idx);
        assert_eq!(got, PathResolution::Resolved(0));
    }

    #[test]
    fn alias_com_ponto_ponto_atravessa_para_fora_do_diretorio_do_config() {
        // M1: baseUrl="." em `apps/web`, alvo "../../packages/shared/src/*"
        // — o alias cross-package mais comum de monorepo. `.`/`..` têm que
        // ser normalizados por segmento, não colados textualmente (o que
        // produziria "apps/web/../../packages/shared/src/util", que não
        // casa nada).
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec!["packages/shared/src/util.ts", "apps/web/src/x.ts"]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                "apps/web".to_string(),
                TsconfigEntry {
                    base_dir: Some(std::path::PathBuf::from("/repo/apps/web")),
                    paths_dir: Some(std::path::PathBuf::from("/repo/apps/web")),
                    paths: vec![(
                        "@shared/*".to_string(),
                        vec!["../../packages/shared/src/*".to_string()],
                    )],
                },
            )],
        );
        let got = resolve_import_path(
            Lang::TypeScript,
            "apps/web/src/x.ts",
            "@shared/util",
            &files,
            &idx,
        );
        assert_eq!(got, PathResolution::Resolved(0));
    }

    #[test]
    fn alias_com_alvo_que_escapa_da_raiz_pula_so_esse_alvo_nao_aborta_a_funcao() {
        // M2: um alvo cujo `..` tenta subir além da raiz do repo não pode
        // abortar `resolve_via_tsconfig` inteira — só aquele alvo é pulado;
        // outro pattern que também casa o source continua sendo tentado.
        // Bônus: o pattern exato (mais específico) é tentado primeiro
        // (Important #2), então é ELE que precisa falhar sem abortar, pra
        // que o pattern com `*` (menos específico) ainda tenha a chance de
        // resolver.
        use crate::imports::tsconfig::TsconfigEntry;
        let files = FileSetIndex::new(vec!["ok/thing.ts"]);
        let idx = TsconfigIndex::from_entries_for_test(
            std::path::Path::new("/repo"),
            vec![(
                String::new(),
                TsconfigEntry {
                    base_dir: Some(std::path::PathBuf::from("/repo")),
                    paths_dir: Some(std::path::PathBuf::from("/repo")),
                    paths: vec![
                        (
                            "@x/thing".to_string(),
                            vec!["../../../escapa-da-raiz".to_string()],
                        ),
                        ("@x/*".to_string(), vec!["ok/*".to_string()]),
                    ],
                },
            )],
        );
        let got = resolve_import_path(Lang::TypeScript, "app.ts", "@x/thing", &files, &idx);
        assert_eq!(got, PathResolution::Resolved(0));
    }
}
