# Hotfix — persist crashou no zellij: guarda contra minificados + margem no buffer pool

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cartoengram analyze` não crasha mais ao persistir repos com assets vendorizados/minificados (ex.: `zellij-client/assets/xterm.js`); o buffer pool do lbug ganha margem adicional para casos não previstos.

**Contexto:** o SP-Bench (2026-07-07/08) rodou `cartoengram analyze` no repo `zellij` e o `persist` crashou com "Buffer manager exception: Unable to allocate memory" durante o `COPY` da tabela `Method`. Investigação (controlador, dados reais): `zellij-client/assets/xterm.js` é um bundle minificado de 290KB — por ser minificado, o arquivo inteiro é UMA linha de ~292KB. O parser encontra 604 "métodos" nessa linha, e cada um herda a linha inteira como `content` (`start_line == end_line`), gerando ~190MB de CSV de conteúdo repetido só para esse arquivo (de um total de ~220MB no `Method.csv`). Isso não é sobre volume de código Rust — é sobre um arquivo vendorizado sendo tratado como código-fonte normal.

**Decisão do usuário (2026-07-08):** aplicar AMBAS as camadas — (1) guarda no ingest contra linhas patologicamente longas (corrige a causa, evita o problema em qualquer repo futuro com asset vendorizado similar); (2) aumento moderado do buffer pool como margem de segurança adicional para casos não previstos.

**Escopo:** `crates/ingest` (guarda de minificado) + `crates/store` (buffer pool). Não é uma nova SP do roadmap — é hotfix pontual sobre código já mergeado (SP1/SP2).

## Global Constraints

- **Guarda de minificado é POR ARQUIVO, na fase de parse** — arquivos com qualquer linha excedendo `MAX_LINE_LEN` (constante a definir no Task 1, referência: 5.000 caracteres — o caso real tem ~292.000, então há folga de ~58x para não pegar código legítimo) não têm símbolos extraídos (nenhum `DefFact`/`CallFact`), mas o **File node continua sendo criado normalmente** (via `build_structure`, que roda a partir do `scan` e independe do `parse` — não mexer nesse caminho). O arquivo é contado num NOVO contador `skipped_minified`, análogo a `skipped_too_large`/`skipped_non_utf8` já existentes.
- **Nunca panic.** A checagem de linha longa é sobre o `source: &str` já lido (mesmo buffer usado por `extract_facts`) — não é leitura extra de disco, é um scan em memória.
- **Buffer pool:** mudar `BUFFER_POOL_SIZE_BYTES` em `crates/store/src/lbug_store.rs` exige atualizar o teste-tripwire `buffer_pool_constants_tripwire` (já existe, projetado exatamente para forçar isso) E re-medir RSS contra corpus real (GitNexus, que já passava, e zellij, que deve passar a passar com as duas camadas juntas) — não só mudar o número.
- TDD binding: RED executado no momento natural e capturado VERBATIM via `tee` (incluindo a linha final de erro/falha), depois GREEN.
- Commits frequentes, mensagens convencionais (`fix(ingest): ...`, `fix(store): ...`).

---

### Task 1: Guarda contra arquivos minificados no ingest

**Files:**
- Modify: `crates/ingest/src/parse.rs`
- Modify: `crates/ingest/src/pipeline.rs` (`AnalyzeReport.skipped_minified`)
- Modify: `crates/cli/src/main.rs` (linha de skips no texto — adicionar `minified=`)

**Interfaces:**
- `parse.rs`: nova constante `const MAX_LINE_LEN: usize = 5_000;` com doc-comment explicando a origem (achado do SP-Bench: `xterm.js` vendorizado no zellij, uma linha de ~292KB virando content de 604 nós Method, estourando o buffer pool do lbug no persist — ver `docs/superpowers/specs/2026-07-07-sp-benchmark-aceitacao.md`).
- Nova função `pub(crate) fn is_minified(source: &str) -> bool` — `true` se `source.lines().any(|l| l.len() > MAX_LINE_LEN)`.
- Novo variante `FileResult::Minified` (ao lado de `NonUtf8`/`Failed`/`Ok`).
- `process_one`: após decodificar `source` como UTF-8 e ANTES de chamar `extract_facts`, checar `is_minified(&source)` → se `true`, retornar `FileResult::Minified` (sem chamar `extract_facts`, sem alocar `FileFacts`).
- `ParseOutput`: novo campo `pub skipped_minified: u32` (Default já cobre `0`).
- `parse_files`: novo braço de match `FileResult::Minified => out.skipped_minified += 1,` (sem `eprintln!` — não é uma falha, é um skip esperado e silencioso, como `skipped_non_utf8`).
- `pipeline.rs` `AnalyzeReport`: novo campo `pub skipped_minified: u32`, populado de `parsed.skipped_minified` em `analyze()`.
- `crates/cli/src/main.rs` `print_text_report`: linha de skips ganha `minified={}` (ex.: `"skips: too_large={} non_utf8={} minified={} failed={} syntax_errors={}"` — escolha a posição que fizer sentido lendo o código atual; `--json` não precisa de mudança, o campo novo aparece automaticamente via serde).

- [ ] **Step 1: Testes (falhando)** — em `parse.rs`, adicionar ao módulo de testes existente:

```rust
#[test]
fn is_minified_flags_giant_single_line() {
    let giant = "x".repeat(MAX_LINE_LEN + 1);
    assert!(is_minified(&giant));
}

#[test]
fn is_minified_false_for_normal_code() {
    let normal = "fn top() {\n    helper();\n}\n";
    assert!(!is_minified(normal));
}

#[test]
fn is_minified_false_right_at_boundary() {
    let boundary = "x".repeat(MAX_LINE_LEN);
    assert!(!is_minified(&boundary));
}

#[test]
fn minified_file_skips_facts_without_panic() {
    let mut parser = tree_sitter::Parser::new();
    // process_one precisa de um ScannedFile real (arquivo em disco) — criar
    // via tempfile, já que a checagem acontece dentro de process_one, não
    // de extract_facts (que não tem acesso a I/O). Ajustar conforme a
    // assinatura real de process_one/ScannedFile.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bundle.js");
    std::fs::write(&path, "x".repeat(MAX_LINE_LEN + 1)).unwrap();
    let file = crate::scan::ScannedFile {
        rel_path: "bundle.js".to_string(),
        abs_path: path,
        lang: crate::languages::Lang::JavaScript,
        size: (MAX_LINE_LEN + 1) as u64,
    };
    match process_one(&mut parser, &file) {
        FileResult::Minified => {}
        other => panic!("esperava Minified, veio {other:?}"),
    }
}
```

(Ajuste os testes ao que existir de fato em `scan.rs`/`languages.rs` — `ScannedFile` e `Lang` já existem no crate, confira os campos exatos antes de escrever. `FileResult` pode precisar de `#[derive(Debug)]` para o `panic!("... {other:?}")` funcionar — adicione se não tiver.)

- [ ] **Step 2: RED** — `cargo test -p cartoengram-ingest parse 2>&1 | tee /tmp/hotfix-task1-red.txt | tail -20` (erro de compilação: `is_minified`/`MAX_LINE_LEN`/`FileResult::Minified` não existem).

- [ ] **Step 3: Implementar** — conforme interfaces acima, em `parse.rs`, `pipeline.rs`, `crates/cli/src/main.rs`.

- [ ] **Step 4: Teste adicional de integração (pipeline)** — em `pipeline.rs` ou num novo teste em `crates/ingest/tests/` (verifique se já existe um diretório de testes de integração; se não, pode ficar como `#[cfg(test)]` dentro de `pipeline.rs` mesmo), provando o comportamento ponta-a-ponta:

```rust
#[test]
fn minified_file_counted_and_excluded_from_symbols_but_file_node_kept() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("normal.py"), "def top():\n    return 1\n").unwrap();
    std::fs::write(dir.path().join("bundle.js"), "x".repeat(6_000)).unwrap();

    let (graph, report) = analyze(dir.path(), &AnalyzeOptions::default()).unwrap();

    assert_eq!(report.skipped_minified, 1);
    // File node do bundle.js existe (via scan/structure, independente do parse).
    // Resolução de StrId→&str é via `graph.strings().get(id)` (não há método
    // `resolve` em KnowledgeGraph — confirmado em crates/graph/src/graph.rs).
    assert!(graph.nodes().iter().any(|n| n.label == cartoengram_graph::NodeLabel::File
        && graph.strings().get(n.file) == "bundle.js"));
    // Nenhum Function/Method veio do bundle.js — só símbolos de normal.py
    let fn_count = graph.nodes().iter().filter(|n| n.label == cartoengram_graph::NodeLabel::Function).count();
    assert_eq!(fn_count, 1, "só 'top' de normal.py; bundle.js não deve gerar símbolos");
}
```

(`nodes()` retorna `&[Node]`, use `.iter()`. Confirme outros detalhes de API — `NodeLabel`, campos de `Node` — lendo `crates/graph/src/graph.rs` antes de escrever, caso algo tenha mudado.)

- [ ] **Step 5: RED do teste de integração** — capturar falha real antes do fix completo (se o Step 3 já implementou tudo, este teste deve falhar só até o Step 3 estar 100% completo; documente a ordem real que você seguiu).

- [ ] **Step 6: GREEN** — `cargo test -p cartoengram-ingest 2>&1 | tee /tmp/hotfix-task1-green.txt | tail -10` e `cargo test -p cartoengram-cli 2>&1 | tail -10` (o texto do CLI mudou — confirme que nenhum teste existente do CLI que faz match textual do relatório quebrou; se algum teste faz assert em `"skips:"` literal, ajuste-o).

- [ ] **Step 7: Commit** — `git commit -m "fix(ingest): pular extração de símbolos em arquivos com linhas patologicamente longas (assets minificados)"`

---

### Task 2: Margem no buffer pool + reverificação contra zellij e GitNexus

**Files:**
- Modify: `crates/store/src/lbug_store.rs` (`BUFFER_POOL_SIZE_BYTES` + doc-comment + teste-tripwire)

**Interfaces:**
- `BUFFER_POOL_SIZE_BYTES`: subir de `160 * 1024 * 1024` para `224 * 1024 * 1024` (proposta — 40% de margem adicional; ajuste se a remedição de RSS do Step 3 abaixo indicar necessidade de outro valor, DENTRO do orçamento de <500MB de RSS de pico da spec SP2).
- Doc-comment da constante: adicionar um parágrafo novo explicando que este bump (2026-07-08) é margem de segurança complementar ao guard de minificados do Task 1 — a causa raiz do crash do zellij foi conteúdo patológico (arquivo minificado), não volume real de dados; o guard do Task 1 já deveria ser suficiente sozinho, este bump é defesa em profundidade para casos não previstos.
- `buffer_pool_constants_tripwire`: atualizar o valor esperado de `160 * 1024 * 1024` para o novo valor, mantendo a mensagem de asserção (ajustar o texto se fizer sentido referenciar este hotfix).

- [ ] **Step 1: Atualizar a constante e o tripwire** — mude `BUFFER_POOL_SIZE_BYTES` e o valor esperado no teste `buffer_pool_constants_tripwire` (Step de implementação direta, já que o teste tripwire É o RED/GREEN natural aqui: ele falha se você mudar só a constante sem atualizar o teste, e passa quando os dois estão sincronizados).

- [ ] **Step 2: RED** — antes de atualizar o teste, rode `cargo test -p cartoengram-store buffer_pool_constants_tripwire 2>&1 | tee /tmp/hotfix-task2-red.txt | tail -10` com a constante já mudada mas o teste ainda não — deve falhar mostrando o valor antigo vs novo.

- [ ] **Step 3: GREEN do tripwire** — atualize o valor esperado no teste, rode de novo, confirme passar: `cargo test -p cartoengram-store 2>&1 | tee /tmp/hotfix-task2-green.txt | tail -10`.

- [ ] **Step 4: Reverificação real contra zellij (a prova de que o hotfix funciona)** — com as duas camadas aplicadas (Task 1 + Task 2), rode de verdade:

```bash
cargo build --release
/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/zellij --json > /tmp/hotfix-zellij.json 2>/tmp/hotfix-zellij-time.txt
```

Critérios: exit 0 (não crasha mais); `skipped_minified >= 1` no JSON; pico de RSS ainda dentro do orçamento de <500MB da spec SP2 (ler `Maximum resident set size` de `/tmp/hotfix-zellij-time.txt`). Cole os números reais no relatório.

- [ ] **Step 5: Reverificação de não-regressão contra GitNexus** (repo que já passava, confirmar que o bump não estourou o orçamento de RSS nem quebrou nada):

```bash
/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json > /tmp/hotfix-gitnexus.json 2>/tmp/hotfix-gitnexus-time.txt
```

Critério: exit 0, RSS de pico ainda <500MB, números de nós/arestas coerentes com a corrida anterior do SP-Bench (ligeiramente menores é esperado se o GitNexus também tiver algum asset minificado incidental — não é regressão, é o guard funcionando; MAIS que antes seria bug).

- [ ] **Step 6: Commit** — `git commit -m "fix(store): margem adicional no buffer pool do lbug (defesa em profundidade pós-guard de minificados)"`

---

### Task 3: Doc de resultados do hotfix

**Files:**
- Create: `docs/superpowers/specs/2026-07-08-hotfix-buffer-pool-minified-resultados.md`

Sem código novo. Registre: causa raiz (com os números da investigação: 604 métodos de `xterm.js`, ~190MB de 220MB do `Method.csv`); as duas mudanças aplicadas; os números reais do Step 4/5 do Task 2 (zellij agora passa, GitNexus não regrediu); referência de volta a `docs/superpowers/specs/2026-07-07-sp-benchmark-aceitacao.md` (o achado que originou este hotfix).

- [ ] **Step 1:** Escrever o doc conforme acima.
- [ ] **Step 2:** `git commit -m "docs(hotfix): resultados da correção do crash de persist no zellij"`

---

## Self-Review (executado na escrita do plano)

1. **Cobertura:** causa raiz (arquivo minificado) → Task 1 (guard); margem de segurança pedida pelo usuário ("ambos") → Task 2 (buffer pool); prova real de que funciona → Task 2 Steps 4-5 (rodadas reais contra zellij e GitNexus, não só testes unitários com fixtures pequenas).
2. **Risco de falso positivo do guard:** limite de 5.000 caracteres tem ~58x de folga abaixo do caso real (~292.000); teste `is_minified_false_for_normal_code` e `is_minified_false_right_at_boundary` cobrem a fronteira.
3. **Não-regressão:** File node de arquivos minificados continua existindo (via `build_structure`, caminho independente do `parse`) — só símbolos (Function/Method/etc.) daquele arquivo são suprimidos; testado explicitamente no Task 1 Step 4.
4. **Consistência de tipo:** `ParseOutput.skipped_minified` (Task 1) flui para `AnalyzeReport.skipped_minified` (mesma task) e para o texto do CLI (mesma task) — sem dependência cruzada de tasks para este campo.
5. **Buffer pool:** Task 2 não inventa um valor sem prova — Steps 4-5 exigem rodar contra os dois repos reais que motivaram a calibração original (GitNexus) e o que causou o crash (zellij), com números colados no relatório, mesma disciplina do SP2 Task 7.
