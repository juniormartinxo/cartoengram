# SP3 — Resolução (imports, scope, heranças/MRO, CALLS cross-file): Design

**Status:** brainstorming concluído · aguardando revisão · **Data:** 2026-07-08
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) §6 M2 · **Antecessores:** SP1+SP2+SP-Bench+hotfix mergeados
**Sucessores:** SP4 (MCP) consome o grafo resolvido; SP5 (busca) e SP6 (communities/processes) dependem das arestas CALLS cross-file daqui. Após o SP3, o `cartoengram-bench` passa a medir um gap de escopo bem menor vs GitNexus.

## 1. Objetivo

O grafo deixa de ser "por arquivo" e passa a ser "do repositório": `cartoengram analyze` resolve imports, escopos léxicos, heranças e dispatch de métodos, emitindo as arestas que dão valor real ao índice — CALLS cross-file, IMPORTS, EXTENDS/IMPLEMENTS, ACCESSES e os metadados METHOD_OVERRIDES/METHOD_IMPLEMENTS. Critério de saída do M2 (spec 001): **O5 verde** — fixtures controladas com contagens validadas contra o GitNexus real (exatas para nós/definições; tolerância ±5% em CALLS).

## 2. Decisões de brainstorming (2026-07-08)

| Questão | Decisão |
|---|---|
| Arquitetura de resolução | **Seguir integralmente o RFC #909 do GitNexus** (estado de produção, não especulativo — Rings 1-4 implementados, sistema legado de tiers deletado no PR #942). Passes específicos primeiro + resolvedor genérico evidence-weighted como rede de segurança. |
| MRO | Espelhar o oráculo: **BFS "first-seen" para dispatch de chamadas em TODAS as 5 linguagens** (inclusive Python); **C3 real só na fase separada de metadados** METHOD_OVERRIDES (só Python). |
| Caller fallback | **File-as-caller** quando não há Function/Method/Constructor/Class/Interface/Struct/Enum ancestral no escopo — com a restrição de anchor labels do oráculo (Variable/Property excluídos, evita self-loops espúrios). Fecha a pendência do SP1 (136k calls_without_enclosing). |
| Confidence | **Constantes fixas por caminho de emissão** (0.85 CALLS, 1.0 IMPORTS/ACCESSES, etc.); escala contínua evidence-weighted só no resolvedor de fallback, como no oráculo. |
| Escopo de arestas | **Paridade total com o pipeline do oráculo**: CALLS + IMPORTS + EXTENDS + IMPLEMENTS + ACCESSES (read/write) + interface-dispatch fan-out + METHOD_OVERRIDES + METHOD_IMPLEMENTS. |
| Decomposição | **Um ciclo único** com plano longo (~12-16 tasks ordenadas). |
| Ambiguidade | "Suppress, don't guess": múltiplos candidatos sem desempate ⇒ **nenhuma aresta** (não existe aresta "unresolved" no grafo; só contadores agregados no report). |

## 3. Errata da spec 001

A spec 001 §6 M2 menciona "imports (**3 tiers de confiança**)". Isso veio do `ARCHITECTURE.md` do GitNexus, que está **desatualizado**: o sistema de tiers (0.95/0.9/0.5) foi deletado do GitNexus no Ring 4 do RFC #909 (PR #942). O comportamento real de produção: IMPORTS com confidence fixa 1.0; resolução de símbolos por escopo léxico (não por tiers de nome). Este design segue o comportamento real; a spec 001 não será editada retroativamente — esta errata é o registro.

## 4. Escopo

**Entra:**
- `ingest`: captura enriquecida nas queries tree-sitter das 5 linguagens — imports (com kind), reference sites (chamadas com receiver, ranges, aridade; leituras/escritas de propriedade), estrutura de escopos léxicos.
- `ingest`: novas fases pós-parse — resolução de path de imports (cadeia de estratégias por linguagem) → materialização de bindings (Tarjan SCC + fixpoint) → árvore de escopos → heranças (EXTENDS/IMPLEMENTS) → passes de emissão (receiver-bound → free-call → fallback genérico → imports) → prune de símbolos locais → fase MRO de metadados.
- `graph`: novos `EdgeType`: Imports, Extends, Implements, Accesses, MethodOverrides, MethodImplements (mantendo Edge == 16 bytes — assert existente no CI).
- `cli`: novos contadores no report (imports resolved/unresolved, calls cross-file, suppressed por motivo agregado).
- Fixtures de oráculo versionadas + golden counts extraídos do GitNexus real.

**Não entra (handoff):** embeddings/busca (SP5); communities/processes/routes (SP6 — inclui a confidence 0.5 de Route→controller); MCP (SP4); staleness lastCommit vs HEAD (SP4); PDG/CFG (não-objetivo da v1); linguagens além das 5.

## 5. Arquitetura (mapeada do oráculo, referências ao código real)

### 5.1 Resolução de imports — duas fases ortogonais

1. **Path-resolution** (raw string → arquivo alvo): cadeia de estratégias por linguagem, primeira que resolve vence; resultado `files: []` = "handled but unresolved" e para a cadeia. Oráculo: `import-resolvers/resolver-factory.ts`. Por linguagem: Python = PEP 328 relativo + proximidade + padrão; TS/JS = estratégia standard (extensões, `index.*`; tsconfig paths fica FORA do SP3 — desvio documentado, raro no corpus e caro de implementar); Rust = `use` agrupado/scoped (`use a::{b, c}`) + padrão.
2. **Binding-materialization**: Tarjan SCC sobre o grafo File→File de imports, ordem reverse-topológica, fixpoint bounded (N = |arestas no SCC|) — nunca trava em ciclo. Produz bindings por module-scope com `linkStatus: linked|unresolved`. Oráculo: `finalize-algorithm.ts`.

**Kinds de import** (vocabulário unificado): `named`, `alias`, `namespace`, `reexport`, `wildcard`, `dynamic-resolved`, `dynamic-unresolved`, `side-effect`. Non-binding: `dynamic-unresolved` (targetFile null, sem binding), `dynamic-resolved`/`side-effect` (aresta IMPORTS sim, binding não).

**Aresta:** `IMPORTS` File→File, confidence **1.0**, dedup por (source, target), reason por linguagem.

### 5.2 Árvore de escopos e resolução de referência

- Escopos léxicos por arquivo (module → class → function → block), bindings por nome, **hard shadow** (primeira scope com QUALQUER binding para o nome interrompe a subida). Python: merge LEGB (local > import/namespace/reexport > wildcard, last-write-wins dentro do tier).
- **Ordem de emissão (load-bearing, invariante I1 do oráculo):**
  1. `preEmitInheritanceEdges` (marca sites de herança como handled);
  2. `emitReceiverBoundCalls` — dispatcher de 8 casos ordenados (super → compound → namespace → classe/estático → typeBinding com ponto → chain → typeBinding simples → value-receiver bridge), primeiro caso que emite vence (invariante I4);
  3. `emitFreeCallFallback` — construtor (`new X()`), implicit-this, scope-chain, e fallback global por nome único **só para JS e Rust** (`allowGlobalFreeCallFallback`);
  4. `emitReferencesViaLookup` — resolvedor genérico de 7 passos com evidence weights (local 0.55, import 0.45, reexport 0.4, namespace 0.4, wildcard 0.3, −0.02/hop de escopo, MRO-depth decaindo 0.5→0.3, owner +0.2, arity ±0.1/−0.15, global 0.35/0.1, multiplicador 0.5× p/ import unresolved; soma capada em 1.0; tie-break: confidence ↓, scope-depth ↑, MRO-depth ↑, origin-priority, id) — **só** para sites não cobertos pelos passes (contrato `handledSites`, invariante I2);
  5. `emitImportEdges`.
- **Caller anchor**: caminha o escopo para cima procurando Function/Method/Constructor (fallback Class/Interface/Struct/Enum); seleção por range quando há overloads; **fallback final = nó File** (chamadas top-level de módulo). Oráculo: `graph-bridge/ids.ts:resolveCallerGraphId`.

### 5.3 Heranças e MRO

- **EXTENDS/IMPLEMENTS**: capturados no parse (superclasses/interfaces), resolvidos via bindings de escopo; confidence **0.85**.
- **MRO de dispatch** (usado pelos passes): `defaultLinearize` BFS first-seen para as 5 linguagens. Rust: `qualified-syntax` — sem auto-resolução de método herdado.
- **Fase MRO de metadados** (roda após prune): METHOD_OVERRIDES (Class→Method vencedor) e METHOD_IMPLEMENTS (método concreto→método de interface). Python usa **C3 real** (fallback BFS se inconsistente); demais first-wins. Confidences: 0.9 (resolvido por ordem MRO), 0.7 (fallback first-definition), Rust sempre resolvedTo=null/0.5; METHOD_IMPLEMENTS 1.0 (match confident) / 0.7 (lenient por aridade). Shadow: método próprio da classe elimina ambiguidade herdada.
- **Interface-dispatch fan-out**: owner primário é Interface ⇒ CALLS secundárias (reason `interface-dispatch`) para cada implementador.

### 5.4 Tabela de confidences (contrato com o oráculo)

| Aresta / caminho | confidence | reason |
|---|---|---|
| CALLS via passes (receiver-bound, free-call, super) | 0.85 | `global` / `import-resolved` / `local-call` |
| CALLS via fallback genérico | soma de evidências ≤ 1.0 | `scope-resolution: <kind>` |
| CALLS interface-dispatch (fan-out) | 0.85 | `interface-dispatch` |
| ACCESSES (read/write) | 1.0 | `read` / `write` |
| IMPORTS | 1.0 | por linguagem |
| EXTENDS / IMPLEMENTS | 0.85 | `scope-resolution: inherits` / `<lang>-structural-implements` |
| METHOD_OVERRIDES | 0.9 / 0.7 / (Rust: 0.5, null) | por estratégia |
| METHOD_IMPLEMENTS | 1.0 / 0.7 | confident / lenient |

### 5.5 Especificidades por linguagem (5 do v1)

| | Python | TypeScript/TSX | JavaScript | Rust |
|---|---|---|---|---|
| super-receiver | `/^super\s*\(/` | `/^super(\s*\(|\s*\.|...)/` | idem TS | nunca |
| global free-call fallback | não | não | **sim** | **sim** |
| field-fallback em method lookup | **sim** | não | não | não |
| MRO dispatch | BFS | BFS | BFS | qualified-syntax |
| MRO metadados | **C3** | first-wins | first-wins | n/a (0.5/null) |
| merge de bindings | LEGB | padrão | padrão | padrão |

TSX = TypeScript com extensão extra (como no oráculo) — nenhuma lógica separada.

### 5.6 Memória (O1) e estruturas

Estruturas de resolução (árvores de escopo, reference sites, índices de dispatch) são **transientes** — vivem durante o analyze e não entram no grafo persistente (Node ≤32B / Edge ==16B preservados; asserts existentes no CI). Orçamento SP3: pico de RSS **≤ 1 GB** no corpus GitNexus (folga 2× sobre o O1 de <2GB; hoje estamos em ~400MB — as estruturas transientes têm teto medido na aceitação). Avaliar liberar `FileFacts`/escopos por arquivo após a emissão (streaming por SCC), como o GitNexus faz com seal/GC.

## 6. Validação contra o oráculo (O5)

1. **Fixtures versionadas** em `crates/ingest/tests/fixtures-sp3/` (pequenas, por cenário: imports named/alias/namespace/wildcard/relativo; shadowing; herança simples/diamante; métodos herdados; chamadas top-level; construtores; re-export; import cíclico; dynamic import).
2. **Golden counts extraídos do GitNexus real**: rodar `gitnexus analyze --force` em cada fixture, consultar o LadybugDB dele via Cypher (contagens por label e por type/reason de CodeRelation), gravar como arquivos golden versionados junto às fixtures, com o commit/versão do GitNexus usado.
3. **Critérios**: contagens exatas para nós estruturais/definições; **±5% em CALLS**; divergências além disso ou justificadas e registradas em `docs/schema-changes.md` (sucessor independente) ou são bug.
4. **Aceitação de sistema**: corpus de stress (5 repos do bench) sem crash, RSS ≤1GB no GitNexus, e re-corrida do `cartoengram-bench` documentando o novo perfil (gap de escopo menor; tempo/memória ainda estruturalmente melhores).

## 7. Riscos

| Risco | Mitigação |
|---|---|
| Maior ciclo até agora — captura tree-sitter nova em 5 linguagens | Plano ordena captura por linguagem como tasks independentes com fixtures próprias; Python+TS primeiro (maior massa no corpus) |
| Fidelidade ao oráculo em detalhes finos (ordem de casos, handledSites) | Invariantes I1/I2/I4 do oráculo viram testes de contrato explícitos; fixtures de oráculo pegam desvios cedo |
| Oráculo tem dois MROs desalinhados — comparar contra o errado | Design fixa qual sistema espelha qual aresta (§5.3); golden counts separados por type |
| Estruturas transientes estourarem O1 em repos grandes | Orçamento ≤1GB medido na aceitação; liberar por arquivo/SCC se necessário |
| tsconfig paths fora do escopo gerar unresolved a mais em TS | Registrado como desvio documentado; contador de unresolved por causa visível no report |
| Golden counts frágeis a versão do GitNexus | Pin da versão do GitNexus usada nos goldens, registrada nos arquivos |
