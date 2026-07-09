# Hotfix — fast-follows do SP3: resultados

**Status:** corrigido e verificado com corridas reais · **Data:** 2026-07-09
**Máquina:** Jarvis · Linux 6.6.87.2-microsoft-standard-WSL2 x86_64 · 8 vCPUs · 98GiB RAM
**Commits:** `17ec9c3` (wildcard-reexport) · `7aab0f0` (correção de nota) · `b72e3ed`+`b0e2ed4` (struct-literal Rust)
**Plano:** [2026-07-09-hotfix-fastfollows-sp3.md](../plans/2026-07-09-hotfix-fastfollows-sp3.md) · **Origem:** [2026-07-09-sp3-aceitacao.md](2026-07-09-sp3-aceitacao.md) §1.1

## 1. As duas correções

### 1.1 Wildcard-reexport (barrel files TS/JS)

`resolve_class_binding`/`resolve_scope_hit` (Tasks 9/10 do SP3) ganharam um fallback (`resolve::common::resolve_binding_recursive`, helper compartilhado com proteção de ciclo via visited-set) que consulta `ImportGraphOutput::module_bindings` quando o arquivo-alvo de um `BindingTarget::ImportedFrom` não define o nome literalmente. Resolve o padrão "barrel file" (`export * from './outro'`) — a causa prioritária que motivou este hotfix.

**Achado adicional durante a revisão**: o fix generaliza corretamente e passou a resolver também `ua()` (reexport com alias), um caso que o GitNexus real NÃO resolve. Investigação profunda (revisor compilou e instrumentou o GitNexus real) confirmou: não é bug nem permissividade perigosa — o binding de `ua()` resolve para o MESMO alvo dentro do próprio oráculo, só que uma camada de deduplicação de CALLS por par (caller, target), alheia a reexport/alias (`free-call-fallback.ts`, Contract Invariant I2), colapsa a segunda aresta antes dela chegar ao grafo final. O cartoengram não replica esse dedup — registrado como consciência futura, não como bug.

### 1.2 Struct-literal Rust como call site

`RS_QUERY` (Rust) ganhou `(struct_expression name: (type_identifier) @call.name)`, e `call_site_context` reconhece `struct_expression` como mais um free call (mirror exato do padrão já aprovado para `new_expression`, Task 10). Confirmado por probe `to_sexp()` real: sem campo `arguments` (structs não têm aridade posicional), `arg_count` fica `None`/desconhecido — comportamento correto e seguro. `free_calls.rs::try_scope_chain` já resolvia corretamente sem NENHUMA mudança, exatamente como previsto na investigação do SP3.

## 2. Estado dos 10 cenários de oráculo (harness `oracle.rs`)

| Cenário | Antes | Depois |
|---|---|---|
| 7 cenários exatos (imports-basicos, shadowing, heranca-simples, heranca-diamante, metodos-herdados, toplevel-calls, ciclo-imports) | ✅ exato | ✅ exato (inalterado) |
| wildcard-reexport | ⚠️ 0 CALLS resolvidas (causa prioritária) | ⚠️ causa prioritária corrigida; diverge só pelo efeito de dedup (ua(), §1.1) + causa pré-existente não relacionada (wild.py) — harness passa com tolerância |
| rust-basico | ⚠️ 2/5 CALLS resolvidas (3 causas) | ⚠️ 3/5 CALLS resolvidas (causa struct-literal corrigida); 2 causas restantes documentadas (scoped-call perde receiver — escopo médio; ausência de type-annotation — limitação sistêmica aceita) |
| construtores | ⚠️ Python `Baz()` sem `__init__` (não é bug, aceito) | ⚠️ inalterado (não fazia parte deste hotfix) |

**Honestidade**: o número de cenários com match EXATO contra `calls_oracle` continua 7/10 — os fast-follows não eliminaram os 3 cenários divergentes por completo (2 das 3 causas do `rust-basico` e o efeito de dedup do `wildcard-reexport` são limitações reais, não bugs, e continuam fora de escopo). O que mudou: as divergências ficaram **menores e mais precisamente explicadas** — a causa mais barata de cada cenário foi eliminada, e o que resta está documentado com causa raiz confirmada (não mais suposição).

## 3. Stress test — 5 repos do corpus

| Repo | RSS antes (SP3) | RSS depois | CALLS antes | CALLS depois | Δ CALLS |
|---|---|---|---|---|---|
| GitNexus | 384.0MB | 385.7MB | 22364 | 22380 | +16 |
| zellij (Rust) | 407.4MB | 383.9MB | 10800 | 12006 | **+1206** |
| d3 | 223.6MB | 212.7MB | 34 | 34 | 0 |
| echarts | 364.0MB | 325.0MB | 7476 | 7488 | +12 |
| claude-code | 453.4MB | 455.3MB | 10235 | 10235 | 0 |

Zero crashes nos 5 repos. RSS na mesma faixa de antes (variação normal entre corridas, sem tendência de crescimento). **zellij teve o maior ganho** (+1206 CALLS, ~11% a mais), como esperado — é o único repo majoritariamente Rust do corpus, e a captura de struct-literal afeta diretamente código Rust idiomático (`Type { campo: valor }` é o padrão de construção mais comum da linguagem). `refs_unresolved` do zellij subiu ligeiramente (84562→85254): o fix REVELA sites de struct-literal que antes eram invisíveis (nem resolvidos nem contados como não-resolvidos); a maioria resolve (as +1206 CALLS), uma fração menor não resolve por referenciar tipos de crates externas (fora do repo indexado) — consequência esperada, não regressão.

d3 e claude-code sem mudança — d3 não tem padrão de barrel-reexport nem código Rust; claude-code aparentemente não exercita os padrões específicos corrigidos nesta rodada (TS/JS majoritário, mas sem barrel files que dependam do fallback recursivo neste corpus específico).

## 4. Testes

`cargo test --workspace`: 100% verde (ingest 197 unit + 2 golden + 11 oracle + 2 resolution_pipeline; workspace completo sem falhas). Nenhuma regressão nos módulos já aprovados do SP3 (`receiver_calls.rs`/`free_calls.rs` mantiveram seus 12+18 testes originais passando — número corrigido na revisão final de branch; a contagem "128+146" do plano se referia a outra medição, não aos testes destes 2 arquivos especificamente).

**Correções da revisão final de branch**: (1) a baseline "clippy estava limpo" citada no plano estava imprecisa — há 2 warnings pré-existentes (`parse.rs:258` `let_and_return`, `cli/src/main.rs:158` `empty format string`), ambos de commits anteriores à base deste hotfix e em código não tocado por ele; confirmado que este hotfix não piora clippy (o código novo é 100% limpo). (2) Débito registrado: o fallback de wildcard-reexport só foi aplicado aos 2 tradutores de CALLS (`resolve_class_binding`/`resolve_scope_hit`) — `heritage::resolve_hit` (EXTENDS/IMPLEMENTS) e `lookup::resolve_binding_to_global` continuam com busca literal, sem o fallback. Uma classe importada via barrel resolveria como alvo de CALLS mas não como superclasse/interface — não exercitado pela fixture atual (extends=0/implements=0), não é regressão, mas fica como inconsistência de semântica entre os 4 tradutores a considerar num SP futuro.

## 5. Conclusão

**Aceito.** As duas causas raiz priorizadas na aceitação do SP3 estão corrigidas, com evidência real (RED/GREEN, corridas nos 5 repos, verificação independente do revisor rodando o GitNexus instrumentado). Nenhuma regressão. As divergências remanescentes nos 3 cenários de oráculo são as mesmas já aceitas/priorizadas no SP3 (menos a fatia corrigida aqui) — nenhuma surpresa nova.
