# Hotfix — fast-follows do SP3: wildcard-reexport + struct-literal Rust

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** as 2 divergências O5 do SP3 marcadas como "fast-follow prioritário, baixo custo/alto valor" (`docs/superpowers/specs/2026-07-09-sp3-aceitacao.md` §1.1) são corrigidas: (1) cadeias de reexport/wildcard (barrel files TS/JS) resolvem CALLS corretamente; (2) struct-literal Rust (`Point{...}`) é reconhecido como call site.

**Contexto:** ambas as causas raiz já foram investigadas a fundo durante o SP3 (Task 13 + revisão final de branch), com evidência empírica contra o oráculo real. Este hotfix não é uma nova SP do roadmap — é correção pontual sobre código já mergeado (SP3).

## Global Constraints

- **Fix 1 (wildcard-reexport) é código de produção já aprovado** (`resolve/receiver_calls.rs`, `resolve/free_calls.rs`, Tasks 9/10 do SP3) — tratar com o mesmo cuidado de qualquer crate de produto: não regredir os testes existentes desses módulos (128+146 testes entre os dois).
- **Fix 2 (struct-literal) é captura nova, aditiva** (mesmo padrão de `new_expression`, Task 10 do SP3) — sem mudança de lógica de resolução (já confirmado que `free_calls.rs::try_scope_chain` resolve corretamente uma vez capturado).
- **Verificar sintaxe real via `to_sexp()` antes de codificar** — mesma disciplina já estabelecida no projeto (Task 3/10 do SP3): não assumir nomes de campo/node kind do tree-sitter sem confirmar.
- TDD binding: RED executado no momento natural e capturado VERBATIM via `tee`, depois GREEN.
- **Reverificar os goldens de oráculo da Task 13** (`crates/ingest/tests/oracle.rs`, cenários `wildcard-reexport` e `rust-basico`) — ambos os fixes devem fazer esses 2 cenários passarem a bater com o golden real do GitNexus (hoje documentados como exceção/divergência); atualizar o harness removendo a exceção quando o fix corrigir o caso.
- Commits frequentes, mensagens convencionais (`fix(ingest): ...`).

---

### Task 1: Fallback de wildcard-reexport em `resolve_class_binding`/`resolve_scope_hit`

**Files:**
- Modify: `crates/ingest/src/resolve/receiver_calls.rs`
- Modify: `crates/ingest/src/resolve/free_calls.rs`
- Modify: `crates/ingest/tests/oracle.rs` (remover exceção do cenário `wildcard-reexport` se o fix resolver)

**Causa raiz (confirmada na revisão final do SP3):** `resolve_class_binding` (`receiver_calls.rs:787-818`) e `resolve_scope_hit` (`free_calls.rs:344-370`) — ao resolver `BindingTarget::ImportedFrom { file, name }` — só procuram `name` em `facts[target_file].defs` (busca literal por def). Quando `name` na verdade é um binding materializado por reexport/wildcard (`ImportGraphOutput.module_bindings[target_file]`, já populado pela Task 6 via `finalize_imports`), a busca falha e retorna `None` — mesmo o binding já existindo, só que em `module_bindings`, nunca consultado.

**Interface:**
```rust
// Ambas as funções ganham um parâmetro novo:
fn resolve_class_binding(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    import_bindings: &[Vec<(StrId, Binding)>],  // NOVO — já disponível no chamador (resolve_receiver_calls)
) -> Option<ClassBindingHit>;

fn resolve_scope_hit(
    hit: LookupHit,
    origin_file: usize,
    facts: &[FileFacts],
    offsets: &[u32],
    rel_path_index: &HashMap<&str, usize>,
    import_bindings: &[Vec<(StrId, Binding)>],  // NOVO — já disponível no chamador (resolve_free_calls)
) -> Option<(u32, usize)>;
```

No braço `BindingTarget::ImportedFrom { file, name }`: se `facts[target_file].defs.iter().find(name)` falhar, tentar `import_bindings[target_file]` procurando `name` (StrId — precisa internar/comparar como as outras buscas por nome já fazem no arquivo) → se achar um `Binding`, resolver ele RECURSIVAMENTE (mesmo match `Def | ImportedFrom | NamespaceOf`) até achar um `Def` real ou esgotar um limite de profundidade.

**Proteção de ciclo obrigatória**: a recursão de fallback (diferente do fixpoint da Task 6, que protege só a MATERIALIZAÇÃO dos bindings) pode ciclar se um binding residual não-resolvido apontar de volta para si mesmo através de uma cadeia. Limite a recursão a um número pequeno de hops (ex.: `facts.len()` como teto — nunca precisaria de mais hops que arquivos existentes) ou passe um `visited: &mut HashSet<usize>` (índices de arquivo já visitados na cadeia atual) e aborte (retorne `None`) se um arquivo já visitado reaparecer.

**Fatoração sugerida (evita duplicar a nova lógica de recursão+fallback duas vezes)**: extraia um helper compartilhado (ex.: `resolve_binding_recursive` em um módulo comum acessível pelos dois arquivos — `resolve/mod.rs` ou similar) que os dois pontos de chamada usam, em vez de escrever a mesma lógica de fallback+recursão duas vezes. Isso NÃO é a consolidação ampla dos "4 tradutores" que a revisão final do SP3 registrou como débito (`heritage::resolve_hit`/`lookup::resolve_binding_to_global` ficam fora do escopo aqui) — é só evitar introduzir uma duplicação NOVA ao implementar este fix.

- [ ] **Step 1: Testes (falhando)** — cenário mínimo: `barrel.ts` faz `export * from './base'` (Python não se aplica aqui — reproduza o padrão real do fixture `wildcard-reexport` do SP3, `crates/ingest/tests/fixtures-sp3/wildcard-reexport/`), um `consumer.ts` importa um nome de `barrel.ts` e chama; hoje 0 arestas CALLS pro nome reexportado, deveria ser ≥1. Inclua um teste de ciclo (2 arquivos se reexportando um do outro, nome nunca definido em nenhum) provando que a recursão TERMINA (retorna `None`, não trava).
- [ ] **Step 2: RED** — `cargo test -p cartoengram-ingest resolve 2>&1 | tee /tmp/hotfix-ff-t1-red.txt | tail -30`.
- [ ] **Step 3: Implementar** — conforme interface acima, nos dois arquivos.
- [ ] **Step 4: GREEN** — `cargo test -p cartoengram-ingest 2>&1 | tee /tmp/hotfix-ff-t1-green.txt | tail -10`; depois rode `cargo test -p cartoengram-ingest --test oracle` e verifique se o cenário `wildcard-reexport` agora bate com o golden real — se sim, remova a exceção documentada em `oracle.rs`/no golden JSON (`crates/ingest/tests/fixtures-sp3/goldens/wildcard-reexport.json`) e ajuste `calls_expected` para `calls_oracle`, documentando a correção.
- [ ] **Step 5: Commit** — `fix(ingest): resolve cadeias de reexport/wildcard via module_bindings como fallback`

---

### Task 2: Struct-literal Rust como call site

**Files:**
- Modify: `crates/ingest/src/languages.rs` (RS_QUERY)
- Modify: `crates/ingest/src/parse.rs` (`call_site_context`)
- Modify: `crates/ingest/tests/oracle.rs` (remover exceção do cenário `rust-basico` para esta causa específica, se as outras 2 do mesmo cenário continuarem como exceção documentada — ver Global Constraints da spec do SP3, causas (a) e (b) do rust-basico NÃO são desta task)

**Causa raiz (confirmada na revisão da Task 13):** GitNexus captura `struct_expression` (`Point { x: 1, y: 2 }`) como call site implícito (`@reference.call.constructor` no oráculo). O cartoengram não tem captura nenhuma para esse node kind — `RS_QUERY` (`languages.rs:112-123`) só reconhece `call_expression`. Confirmado que, uma vez capturado como `RefSite{Call, receiver:None, name:"Point"}`, `free_calls.rs::try_scope_chain` JÁ resolve corretamente sem nenhuma mudança de lógica de resolução (`ScopeTree::lookup("Point")` acha o Struct; como não é `NodeLabel::Class`, não entra no branch de preferência por Constructor, aponta direto pro Struct).

**Passo obrigatório antes de codificar**: escreva um probe temporário com `to_sexp()` real sobre `Point { x: 1, y: 2 };` (fonte Rust) para confirmar o node kind exato (`struct_expression`) e o nome do campo do tipo (`name`, esperado por analogia com `struct_item name: (type_identifier) @name`) — CONFIRME, não assuma. Reverta o probe depois.

**Interface (mirror exato do padrão `new_expression` da Task 10 — ver `languages.rs:65-90`, `parse.rs:463-475`)**:
```
// RS_QUERY, novo padrão:
(struct_expression name: (type_identifier) @call.name)

// call_site_context, is_call ganha "struct_expression":
let is_call = |k: &str| matches!(k, "call" | "call_expression" | "new_expression" | "struct_expression");
```
`struct_expression` não tem campo `arguments` (structs usam `field_initializer_list`, não posicional) — `parent.child_by_field_name("arguments")` retornará `None` naturalmente para esse node kind, o que já é o comportamento CORRETO (aridade desconhecida/`None` para struct literals, não elimina candidatos por aridade — consistente com a Opção A de comparação de aridade já usada em todo o pipeline).

- [ ] **Step 1: Probe real** — confirme o node kind/campo via `to_sexp()`, documente no relatório o que encontrou.
- [ ] **Step 2: Testes (falhando)** — `Point { x: 1, y: 2 };` (Rust) deve produzir `RefSite{Call, receiver:None, name:"Point", arg_count:None}`; struct-literal SEM campos (`Empty {}`) também deve capturar; um struct-literal usado como expressão de retorno/inicialização de variável (`let p = Point { x:1, y:2 };`) também deve capturar (não só statement solto).
- [ ] **Step 3: RED** — `cargo test -p cartoengram-ingest parse 2>&1 | tee /tmp/hotfix-ff-t2-red.txt | tail -20`.
- [ ] **Step 4: Implementar** — conforme interface acima.
- [ ] **Step 5: GREEN** — `cargo test -p cartoengram-ingest 2>&1 | tee /tmp/hotfix-ff-t2-green.txt | tail -10`; teste de integração confirmando que `free_calls.rs` resolve o struct-literal pro Struct SEM nenhuma mudança em `free_calls.rs` (prova que a alegação da Task 13 estava certa); rode `cargo test -p cartoengram-ingest --test oracle` — o cenário `rust-basico` deve melhorar (essa causa específica corrigida), mas as OUTRAS 2 causas documentadas nesse mesmo golden (scoped-call perde receiver, type-annotation ausente) continuam divergentes — NÃO remova a exceção inteira do cenário, só ajuste `calls_expected` refletindo a contagem real pós-fix e anote no golden que 1 das 3 causas foi corrigida.
- [ ] **Step 6: Commit** — `feat(ingest): captura struct-literal Rust como call site implícito`

---

### Task 3: Aceitação

**Files:**
- Create: `docs/superpowers/specs/2026-07-09-hotfix-fastfollows-sp3-resultados.md`

Sem código novo. Pré-condição: Tasks 1-2 concluídas, tree limpa.

- [ ] **Step 1:** `cargo test --workspace` completo (background) — 100% verde.
- [ ] **Step 2:** `cargo build --release` (background); rodar `cartoengram analyze` nos 5 repos do corpus de stress (background) — confirmar zero crash, RSS ainda dentro do orçamento (~1GB), e reportar se `refs_unresolved`/`calls_without_enclosing` mudaram de forma sensata (esperado: pequena queda em `refs_unresolved`, já que mais sites resolvem agora).
- [ ] **Step 3:** `cargo test -p cartoengram-ingest --test oracle` — confirmar contagem final de cenários exatos (esperado: melhorar de 7/10 para mais perto de 9/10, já que as duas causas mais baratas dos 3 cenários divergentes ficam corrigidas — `wildcard-reexport` deve virar exato; `rust-basico` melhora mas continua com 2 causas documentadas).
- [ ] **Step 4:** Doc de resultados (máquina, commit, números reais, comparação antes/depois) + commit.

---

## Self-Review (executado na escrita do plano)

1. **Cobertura**: as 2 causas raiz identificadas na Task 13/revisão final do SP3 → Tasks 1/2; proteção de ciclo (risco real, não coberto no achado original) → Task 1 explicitamente; verificação empírica antes de codificar (padrão do projeto) → Task 2 Step 1.
2. **Placeholder scan**: nenhum TBD — as duas causas raiz já vêm com localização exata de arquivo:linha da investigação do SP3; único ponto de investigação nova é a confirmação de node kind via `to_sexp()` (Task 2 Step 1), que é exatamente o tipo de verificação empírica pontual esperada, não um placeholder.
3. **Type consistency**: `import_bindings: &[Vec<(StrId, Binding)>]` já existe como parâmetro nas funções PAI (`resolve_receiver_calls`/`resolve_free_calls`) — só precisa ser passado adiante, sem mudança de tipo. Interface de `call_site_context`/RS_QUERY segue o padrão já estabelecido e testado da Task 10 (`new_expression`), sem tipo novo.
4. **Risco de regressão em oracle.rs**: Task 1/2 tocam os goldens da Task 13 (já aprovada) — cada task só ajusta o cenário que sua correção afeta, documentando a mudança, não removendo exceções indevidamente (Task 2 explicitamente NÃO remove as outras 2 causas do `rust-basico`).
