# SP3 — Resolução: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cartoengram analyze` resolve imports, escopos, heranças e dispatch, emitindo CALLS cross-file + IMPORTS + EXTENDS/IMPLEMENTS + ACCESSES + METHOD_OVERRIDES/METHOD_IMPLEMENTS com paridade de comportamento com o GitNexus (RFC #909), validada por fixtures de oráculo (O5).

**Architecture:** captura enriquecida no `ingest` (imports com kind, reference sites com receiver/aridade/range, property defs, heranças, escopos) → novas fases transientes: path-resolution de imports → materialização de bindings (Tarjan SCC + fixpoint) → árvore de escopos → heranças → índice de dispatch MRO (BFS) → passes de emissão (receiver-bound 8 casos → free-call → fallback genérico evidence-weighted → IMPORTS) → fase MRO de metadados (C3 p/ Python). Estruturas de resolução NUNCA entram no `KnowledgeGraph` persistente.

**Tech Stack:** herdado (tree-sitter, rayon, hashbrown); nenhuma dependência nova prevista (Tarjan/C3/BFS são implementações contidas).

**Spec:** `docs/superpowers/specs/2026-07-08-sp3-resolucao-design.md` · **Oráculo:** `~/apps/community/GitNexus` (arquivos citados por task)

## Global Constraints

- **Fidelidade ao RFC #909** (decisão do usuário): algoritmos, ordem de emissão e confidences espelham o oráculo. Tabela de confidences do design §5.4 é CONTRATO — os valores exatos (0.85 CALLS via passes, 1.0 IMPORTS/ACCESSES, 0.85 EXTENDS/IMPLEMENTS, 0.9/0.7 METHOD_OVERRIDES, 1.0/0.7 METHOD_IMPLEMENTS, Rust MRO 0.5/null) aparecem em testes.
- **Invariantes do oráculo viram testes de contrato:** I1 (ordem de emissão: heranças pre-emit → receiver-bound → free-call → lookup genérico → imports), I2 (site entra em `handled` sse aresta emitida; exceções: free-call marca pós-tentativa incondicional, heranças pre-marcam incondicional), I4 (ordem dos 8 casos do receiver-bound; primeiro que emite vence).
- **Ambiguidade = supressão:** >1 candidato sem desempate ⇒ NENHUMA aresta (não existe aresta "unresolved"); somente contadores agregados no report.
- **Estruturas transientes:** ScopeTree, reference sites, índices de dispatch e de imports vivem só durante o `analyze` — jamais entram no `KnowledgeGraph`. Os asserts de layout (Node ≤32B, Edge ==16B) devem continuar passando; `EdgeType` já contém todos os tipos necessários (NÃO adicionar variantes).
- **Desvio documentado único:** `tsconfig paths` fora do SP3 — imports TS dependentes viram `unresolved` (contado no report).
- **TSX = TypeScript:** mesma lógica de resolução; só a grammar difere (como já é no parse do SP1).
- **O CALLS same-file do SP1 (build.rs) é SUPERSEDIDO** pela nova pipeline (o caso local é coberto pelo scope-chain do free-call, reason `local-call`). A remoção acontece na integração (Task 12), não antes — até lá as fases novas são construídas e testadas isoladamente sem quebrar o `analyze` existente.
- TDD binding: RED executado no momento natural e capturado VERBATIM via `tee` (incluindo a linha final de erro), depois GREEN. Relatório sem transcript real é rejeitado.
- **Builds/testes de workspace compilam o lbug (C++):** rodar em background quando envolver `cargo test` sem `-p`; nunca declarar falha por timeout de foreground.
- Consultar o oráculo (arquivos citados por task) para semântica fina; fixtures de teste reproduzem os comportamentos, não o código.
- Commits frequentes, mensagens convencionais (`feat(ingest): ...`, `feat(graph): ...` etc.).

---

### Task 1: Fatos enriquecidos — tipos novos em `parse.rs` (sem queries ainda)

**Files:**
- Modify: `crates/ingest/src/parse.rs`

**Interfaces (substituem/estendem os fatos do SP1):**
```rust
pub enum ImportKind { Named, Alias, Namespace, Reexport, Wildcard, DynamicResolved, DynamicUnresolved, SideEffect }
pub struct ImportedName { pub name: String, pub alias: Option<String> }
pub struct ImportFact { pub kind: ImportKind, pub source: String /* raw module string */, pub names: Vec<ImportedName>, pub line: u32 }

pub enum RefKind { Call, Read, Write }
pub struct RefSite {
    pub kind: RefKind,
    pub name: String,                    // identificador referenciado (último segmento)
    pub receiver: Option<String>,        // texto cru do receiver (`self`, `models.User`, `foo()`), None p/ free calls
    pub arg_count: Option<u8>,           // aridade do call site (None p/ Read/Write)
    pub line: u32,
    pub start_byte: u32, pub end_byte: u32, // p/ caller-anchor por range
}

// DefFact ganha: pub arg_count: Option<u8> (aridade de Function/Method/Constructor),
//                pub start_byte: u32, pub end_byte: u32,
//                pub heritage: Vec<String> (nomes crus de superclasses/interfaces/traits; vazio p/ não-classe)
// FileFacts: `calls: Vec<CallFact>` é substituído por `refs: Vec<RefSite>`;
//            ganha `imports: Vec<ImportFact>` e `scopes: Vec<ScopeFact>` (Task 4 define ScopeFact; aqui só o Vec vazio).
```

- [ ] **Step 1: Testes (falhando)** — testes de construção/roundtrip dos tipos + atualização dos testes existentes de `parse.rs` que referenciam `CallFact` (eles passam a montar `RefSite` com os novos campos; os valores esperados de name/line dos 6 testes SP1 não mudam).
- [ ] **Step 2: RED** — `cargo test -p cartoengram-ingest 2>&1 | tee /tmp/sp3-t1-red.txt | tail -20`.
- [ ] **Step 3: Implementar** — tipos + adaptação mínima de `extract_facts` (preencher `receiver: None`, `arg_count`, ranges a partir dos nodes tree-sitter já capturados; `imports`/`scopes` vazios por enquanto).
- [ ] **Step 4: GREEN** — suíte do ingest verde; `build.rs` ajustado mecanicamente ao rename (`calls`→`refs`) sem mudança de comportamento.
- [ ] **Step 5: Commit** — `feat(ingest): fatos enriquecidos — RefSite/ImportFact e aridade/ranges em DefFact`

---

### Task 2: Captura de imports nas 5 linguagens

**Files:**
- Modify: `crates/ingest/src/languages.rs` (queries + capture indexes de import)
- Modify: `crates/ingest/src/parse.rs` (extração de `ImportFact`)

**Oráculo:** `gitnexus-shared/src/scope-resolution/types.ts:94-236` (kinds), providers `languages/{python,typescript,javascript,rust}*`.

**Vetores de teste (fixtures inline, por linguagem — o RED/GREEN é sobre estes):**
- Python: `import os` (Namespace, source=os), `import numpy as np` (Namespace+alias), `from .mod import A, B as C` (Named, source=.mod, names=[A,(B,C)]), `from pkg import *` (Wildcard), `importlib.import_module(f"p.{x}")` (DynamicUnresolved).
- TS/TSX: `import { X, Y as Z } from './m'` (Named), `import * as ns from './m'` (Namespace), `import D from './m'` (Named, name=default→D como alias — seguir o oráculo: default import é Named com name `default`), `export { A } from './m'` (Reexport), `export * from './m'` (Wildcard+Reexport → kind Wildcard com flag de reexport? NÃO: seguir o vocabulário do oráculo — `export * from` é `wildcard`), `import('./feat')` literal (DynamicResolved), `import(expr)` (DynamicUnresolved), `import './polyfill'` (SideEffect).
- JS: ESM idem TS (require() NÃO é import — é call site, coberto pelo fallback global do free-call).
- Rust: `use a::b::C;` (Named), `use a::B as C;` (Alias), `use a::{B, C};` (Named ×2, mesmo source), `pub use a::B;` (Reexport), `use a::*;` (Wildcard).

- [ ] **Step 1: Testes (falhando)** — um teste por linguagem com os vetores acima, assert exato de `Vec<ImportFact>` (kind/source/names/line).
- [ ] **Step 2: RED** — `cargo test -p cartoengram-ingest import 2>&1 | tee /tmp/sp3-t2-red.txt | tail -20`.
- [ ] **Step 3: Implementar** — queries de import por linguagem + extração. Rust: desagrupar `use a::{b,c}` em N facts.
- [ ] **Step 4: GREEN** + suíte completa do ingest.
- [ ] **Step 5: Commit** — `feat(ingest): captura de imports com kind nas 5 linguagens`

---

### Task 3: Captura enriquecida — receivers, ACCESSES sites, property defs, heranças

**Files:**
- Modify: `crates/ingest/src/languages.rs`
- Modify: `crates/ingest/src/parse.rs`

**Oráculo:** queries dos providers; `receiver-bound-calls.ts` (o que precisa de receiver); Property label no schema baseline.

**Vetores de teste (mínimos obrigatórios por linguagem):**
- Receiver em calls: Python `obj.m()` → RefSite{Call, name=m, receiver=Some("obj")}, `self.helper()` → receiver=Some("self"), `models.User()` → name=User, receiver=Some("models"); TS `this.run()`, `svc.api.get()` (receiver composto `svc.api`); Rust `cfg.load()` (field_expression), `Api::new()` (scoped → receiver=Some("Api")).
- Aridade: `f(a, b)` → arg_count=Some(2); `f()` → Some(0).
- ACCESSES sites: TS `this.count = 1` → RefSite{Write, name=count, receiver=Some("this")}, `return this.count` → Read; Python `self.total += x` → Write; Rust `self.n = 1` → Write. (Somente acessos com receiver — paridade com o oráculo, que emite ACCESSES a partir de member access.)
- Property defs: TS `class A { count: number }` → DefFact{Property, name=count}; Python atributos de classe (`x = 1` no corpo da classe) → Property; Rust `struct S { field: u32 }` → Property.
- Heranças: Python `class B(A):` → heritage=["A"], `class C(A, B):` → ["A","B"]; TS `class B extends A implements I, J` → ["A","I","J"] (ordem: extends primeiro); Rust `impl Trait for S` → heritage de S ganha "Trait" (IMPLEMENTS).
- Constructor: TS `constructor(...)` → DefFact{Constructor}; Python `__init__` → Method (como no oráculo).

- [ ] **Step 1: Testes (falhando)** — por linguagem, asserts exatos dos vetores.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t3-red.txt`.
- [ ] **Step 3: Implementar** — queries + extração; atenção: um `call` com receiver NÃO deve também emitir um Read do receiver (dedup site).
- [ ] **Step 4: GREEN** + suíte completa; golden test do SP1 (`--out` JSONL) atualizado se contagens de nós mudarem (Property novo) — mudanças esperadas documentadas no relatório.
- [ ] **Step 5: Commit** — `feat(ingest): receivers, sites de leitura/escrita, property defs e cláusulas de herança`

---

### Task 4: Escopos léxicos — captura + ScopeTree transiente

**Files:**
- Modify: `crates/ingest/src/languages.rs` (captura de scope-forming nodes)
- Create: `crates/ingest/src/scopes.rs`
- Modify: `crates/ingest/src/parse.rs` (`ScopeFact { kind: ScopeKind /* Module|Class|Function|Block */, start_byte: u32, end_byte: u32 }`)
- Modify: `crates/ingest/src/lib.rs`

**Oráculo:** `gitnexus-shared/src/scope-resolution/finalize-algorithm.ts` (merge de bindings), `scope/walkers.ts`, `graph-bridge/ids.ts:234-270` (caller anchor).

**Interfaces:**
```rust
pub struct ScopeTree { /* arena de escopos por arquivo: parent, kind, range, bindings: HashMap<StrId, Binding> */ }
pub enum BindingOrigin { Local, Import, Reexport, Namespace, Wildcard }
pub struct Binding { pub target: BindingTarget /* Def(local def idx) | ImportedFrom { file, name } | NamespaceOf(file) */, pub origin: BindingOrigin }
impl ScopeTree {
    pub fn scope_at(&self, byte: u32) -> ScopeId;                 // escopo mais interno contendo o byte
    pub fn lookup(&self, from: ScopeId, name: StrId) -> LookupHit; // hard shadow + depth
    pub fn caller_anchor(&self, from: ScopeId, defs: &[DefFact], at: (u32,u32)) -> CallerAnchor; // Def(idx) | FileFallback
}
```

**Semânticas obrigatórias (viram testes):**
1. **Hard shadow:** primeira scope na subida com QUALQUER binding para o nome interrompe — mesmo se o kind não servir.
2. **LEGB (Python):** dentro do mesmo module-scope, Local > Import/Namespace/Reexport > Wildcard; last-write-wins dentro do mesmo tier. Demais linguagens: padrão (sem tiers, última declaração vence).
3. **Caller anchor:** sobe procurando Function/Method/Constructor; fallback Class/Interface/Struct/Enum; **Variable/Property NUNCA são anchor** (bug histórico do oráculo: self-loop `Function:create→Function:create`); seleção por range quando múltiplos candidatos no mesmo escopo; sem anchor ⇒ `FileFallback`.

- [ ] **Step 1: Testes (falhando)** — cobrem as 3 semânticas + `scope_at` em escopos aninhados; teste específico: chamada top-level de módulo → FileFallback; variável top-level com mesmo nome de função irmã → anchor NÃO é a Variable.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t4-red.txt`.
- [ ] **Step 3: Implementar** — captura de ScopeFacts (function/class/block bodies por linguagem; module = arquivo inteiro implícito) + ScopeTree.
- [ ] **Step 4: GREEN** + suíte completa.
- [ ] **Step 5: Commit** — `feat(ingest): árvore de escopos léxicos com hard shadow, LEGB e caller anchor`

---

### Task 5: Path-resolution de imports (cadeia de estratégias)

**Files:**
- Create: `crates/ingest/src/imports/paths.rs` (módulo `imports/` novo)
- Modify: `crates/ingest/src/lib.rs`

**Oráculo:** `import-resolvers/{resolver-factory.ts,configs/python.ts,configs/typescript-javascript.ts,configs/rust.ts,standard.ts}`.

**Interfaces:**
```rust
pub enum PathResolution { Resolved(usize /* índice em files */), HandledUnresolved, Unhandled }
pub fn resolve_import_path(lang: Lang, importer_rel: &str, source: &str, files: &FileSetIndex) -> PathResolution
// FileSetIndex: lookup por rel_path exato + por stem (p/ extensões/index)
```

**Semânticas (viram testes):**
- Python: PEP 328 — `.mod`/`..pkg.mod` relativos ao importer; absoluto `pkg.mod` → busca por proximidade (`pkg/mod.py`, `pkg/mod/__init__.py`) do importer para a raiz; não achou ⇒ HandledUnresolved (stdlib/3rd-party).
- TS/JS: relativo `./m` → tenta `m.ts, m.tsx, m.js, m/index.ts, m/index.tsx, m/index.js` (nesta ordem); specifier sem `./` (bare) ⇒ HandledUnresolved (node_modules fora do índice); **tsconfig paths ⇒ HandledUnresolved** (desvio documentado).
- Rust: `crate::a::b` → `src/a/b.rs` | `src/a/b/mod.rs`; `super::x` relativo ao módulo do importer; `self::x`; caminho externo (crate de terceiros) ⇒ HandledUnresolved.

- [ ] **Step 1: Testes (falhando)** — matriz de casos acima com um FileSetIndex sintético (sem disco).
- [ ] **Step 2: RED** — tee `/tmp/sp3-t5-red.txt`.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): path-resolution de imports por cadeia de estratégias (PEP328/standard/rust)`

---

### Task 6: Materialização de bindings — Tarjan SCC + fixpoint

**Files:**
- Create: `crates/ingest/src/imports/finalize.rs`

**Oráculo:** `gitnexus-shared/src/scope-resolution/finalize-algorithm.ts` (SCC + reverse-topo + fixpoint bounded N=|arestas no SCC|; non-binding kinds).

**Interfaces:**
```rust
pub struct ImportGraphOutput {
    pub module_bindings: Vec<Vec<(StrId, Binding)>>,   // por arquivo: bindings vindos de imports
    pub namespace_targets: Vec<Vec<(StrId, usize)>>,   // por arquivo: nome-de-namespace → arquivo alvo
    pub import_edges: Vec<(usize, usize)>,             // pares (from_file, to_file) dedupados p/ IMPORTS
    pub unresolved_imports: u32,
}
pub fn finalize_imports(facts: &[FileFacts], resolutions: &[Vec<PathResolution>], interner: &mut Interner) -> ImportGraphOutput
```

**Semânticas (viram testes):**
1. Named/Alias → binding do nome (alias vence) apontando `ImportedFrom{file,name}`; Namespace → `NamespaceOf(file)` + entrada em namespace_targets; Reexport → binding re-exportado (segue cadeia A reexporta de B que define — fixpoint resolve em ≤N iterações); Wildcard → bindings de todos os exports do alvo com origin Wildcard.
2. **Ciclo de imports** (A importa B, B importa A) não trava: SCC processado com fixpoint bounded; bindings resolvíveis dentro do bound resolvem, resto fica `linkStatus` unresolved.
3. Non-binding: DynamicUnresolved sem aresta e sem binding; DynamicResolved/SideEffect COM aresta IMPORTS, SEM binding.
4. `import_edges` dedup por par.

- [ ] **Step 1: Testes (falhando)** — cadeia de reexport 3 níveis; ciclo A↔B; wildcard expandindo defs exportadas; dynamic/side-effect; dedup.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t6-red.txt`.
- [ ] **Step 3: Implementar** (Tarjan iterativo, sem recursão — arquivos podem ser milhares).
- [ ] **Step 4: GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): materialização de bindings de import com SCC e fixpoint bounded`

---

### Task 7: Heranças — EXTENDS/IMPLEMENTS + pre-emit marking

**Files:**
- Create: `crates/ingest/src/resolve/heritage.rs` (módulo `resolve/` novo)

**Interfaces:**
```rust
pub struct HeritageOutput {
    pub edges: Vec<ResolvedEdge>,       // EXTENDS (classe→classe) e IMPLEMENTS (classe→interface/trait), confidence 85
    pub parents: Vec<Vec<u32>>,         // por def de classe: índices dos pais resolvidos (ordem de declaração) — insumo do MRO
    pub handled_sites: HashSet<SiteId>, // sites de herança pre-marcados (I2)
}
```
Resolução do nome cru de heritage via `ScopeTree::lookup` do escopo da classe (bindings locais + imports). Não resolvido ⇒ sem aresta (supressão), pai ausente no `parents`.
Rust: `impl Trait for S` ⇒ IMPLEMENTS S→Trait. Reason: `scope-resolution: inherits` / `<lang>-structural-implements` (conferir strings exatas no oráculo e fixá-las nos testes).

- [ ] **Step 1: Testes (falhando)** — herança same-file; via import; diamante (C(A,B)); interface TS; impl Rust; nome não resolvido ⇒ 0 arestas e 0 pais.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t7-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): arestas EXTENDS/IMPLEMENTS resolvidas por escopo com pre-emit marking`

---

### Task 8: Índice de dispatch MRO (BFS) + membros + overloads

**Files:**
- Create: `crates/ingest/src/resolve/dispatch.rs`

**Oráculo:** `scope-resolution/passes/mro.ts` (`defaultLinearize` BFS first-seen), `receiver-bound-calls.ts` (pickOverload, arityCompatibility, OVERLOAD_AMBIGUOUS).

**Interfaces:**
```rust
pub struct DispatchIndex { /* por classe: mro (BFS first-seen sobre parents), membros próprios por nome */ }
impl DispatchIndex {
    pub fn mro_for(&self, class_def: u32) -> &[u32];  // ancestrais em ordem BFS, sem self
    pub fn find_member(&self, class_def: u32, name: StrId, arity: Option<u8>) -> MemberLookup; // Found(def) | Ambiguous | NotFound
}
pub enum ArityCompat { Compatible, Unknown, Incompatible }
```

**Semânticas (viram testes):**
1. BFS first-seen: diamante `D(B,C)`, `B(A)`, `C(A)` ⇒ mro_for(D) = [B, C, A] (A uma vez, first-seen).
2. **Rust: mro_for sempre vazio** (`qualified-syntax` — sem auto-resolução herdada).
3. `find_member` caminha [self, ...mro] em ordem; em cada nível, filtra por arity: remove Incompatible só se existe ≥1 Compatible; **>1 sobrevivente no mesmo nível sem desempate ⇒ Ambiguous** (supressão a jusante).
4. Aridade com default params/varargs ⇒ Unknown (não elimina).

- [ ] **Step 1: Testes (falhando)** — os 4 acima + método próprio shadowing herdado.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t8-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): índice de dispatch com MRO BFS, lookup de membros e aridade`

---

### Task 9: Pass 1 — emitReceiverBoundCalls (8 casos) + ACCESSES + fan-out

**Files:**
- Create: `crates/ingest/src/resolve/receiver_calls.rs`

**Oráculo:** `scope-resolution/passes/receiver-bound-calls.ts` (docstring dos casos, linhas 1-60; invariantes I4/I5).

**Comportamento (ordem load-bearing — teste de contrato I4):**
0. super-receiver (por linguagem: Python `/^super\s*\(/`, TS/JS `/^super(\(|\.|...)/`, Rust nunca) → MRO walk pulando self;
1. receiver composto (contém `.` ou `(`) → resolução composta (namespace.Class, cadeia);
2. receiver é namespace import → def exportada do arquivo alvo;
3. receiver resolve a classe (estático) → MRO walk;
4. typeBinding com ponto (`models.User`) → namespace + classe;
5. typeBinding encadeado;
6. typeBinding simples (`self`/`this` sintetizado inclui) → MRO walk + find_member;
7. value-receiver bridge (objeto-literal como serviço) — último recurso.
Primeiro caso que emite vence; site emitido entra em `handled` (I2).
**ACCESSES:** sites Read/Write com receiver resolvido → aresta ACCESSES confidence **1.0**, reason `read`/`write`.
**Fan-out:** owner primário é Interface ⇒ CALLS extra reason `interface-dispatch` p/ cada implementador (exceto alvo primário).
**CALLS:** confidence **0.85**; reason `global` (same-file) / `import-resolved` (cross-file). Caller = `caller_anchor` (File fallback incluso). Ambíguo ⇒ suprime + contador.

- [ ] **Step 1: Testes (falhando)** — mínimo: `self.helper()` (Python, same-file); `obj.method()` herdado via MRO (chega no pai certo do diamante); `ns.func()` via namespace import (cross-file, reason import-resolved); estático `Class.create()`; `this.count = 1` → ACCESSES Write 1.0; interface com 2 impls → fan-out 2 arestas extras; overload ambíguo ⇒ 0 arestas + contador; **teste de contrato da ordem** (site que casaria em 2 casos → resolvido pelo primeiro).
- [ ] **Step 2: RED** — tee `/tmp/sp3-t9-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): pass receiver-bound com 8 casos, ACCESSES e interface-dispatch`

---

### Task 10: Pass 2 — emitFreeCallFallback

**Files:**
- Create: `crates/ingest/src/resolve/free_calls.rs`

**Oráculo:** `scope-resolution/passes/free-call-fallback.ts`.

**Comportamento:** para sites Call sem receiver e não-handled: (a) forma construtora (`new X()` TS/JS; `X()` Python quando X resolve a classe; `X::new()` Rust já tem receiver) → CALLS para a classe/construtor conforme oráculo (`constructorCallTargetsClass`); (b) implicit-this (mesmo escopo de classe); (c) scope-chain (`ScopeTree::lookup` — local/import bindings), reason `local-call` (same-file) / `import-resolved` (cross-file), confidence 0.85; (d) **fallback global por nome único no workspace — SÓ JavaScript e Rust**; >1 candidato global ⇒ suprime. Marca `handled` incondicionalmente pós-tentativa (semântica de dedup por (caller,target) — I2 exceção documentada).

- [ ] **Step 1: Testes (falhando)** — chamada local; via named import; `new X()`; global único (JS) resolve / global único (Python) NÃO resolve (gate por linguagem); global com 2 candidatos ⇒ suprime; top-level ⇒ caller é o File node.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t10-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): pass free-call com construtores, scope-chain e fallback global gated`

---

### Task 11: Pass 3 — fallback genérico evidence-weighted + Fase MRO de metadados

**Files:**
- Create: `crates/ingest/src/resolve/lookup.rs` (evidence weights)
- Create: `crates/ingest/src/resolve/mro_meta.rs` (METHOD_OVERRIDES/IMPLEMENTS)

**Oráculo:** `gitnexus-shared/src/scope-resolution/registries/lookup-core.ts` + `evidence-weights.ts` + `origin-priority.ts` + `tie-breaks.ts`; `mro-processor.ts` + `model/resolve.ts:46-202` (c3Linearize).

**lookup.rs — pesos EXATOS (contrato, viram consts testadas):**
```
local 0.55 | import 0.45 | reexport 0.40 | namespace 0.40 | wildcard 0.30
scope_chain_per_depth −0.02/hop | type_binding_by_mro_depth [0.50,0.42,0.36,0.32,0.30]
owner_match +0.20 | arity_compatible +0.10 | arity_incompatible −0.15
global_qualified 0.35 | global_name 0.10 | dynamic_import_unresolved 0.02
unlinked_import_multiplier 0.5× | soma capada em 1.0
tie-break: confidence ↓, scope_depth ↑, mro_depth ↑, origin_priority (local<import<reexport<namespace<wildcard<global-qualified<global-name), id determinístico
```
Roda SÓ sobre sites não-handled (I2). Reason: `scope-resolution: <kind>`.

**mro_meta.rs:** roda por último. Python: **c3Linearize** real (merge C3; inconsistente/cíclico ⇒ fallback BFS); TS/JS: first-wins (BFS declaração); Rust: sempre resolvedTo=null confidence **0.5** reason "requires qualified syntax". METHOD_OVERRIDES: 0.9 (por ordem MRO) / 0.7 (fallback first-definition); shadow por método próprio elimina ambiguidade. METHOD_IMPLEMENTS: 1.0 (match confident por tipos/aridade exata) / 0.7 (lenient por aridade).

**Vetor de teste C3 obrigatório** (o clássico que diverge de BFS): `class X(A,B)`, `class Y(B,A)`, `class Z(X,Y)` ⇒ C3 falha (inconsistente) ⇒ fallback BFS documentado; e `D(B,C)/B(A)/C(A)` ⇒ C3 = [B,C,A] (igual BFS aqui) mas `E(C,B)/...` valida a ordem C3 real.

- [ ] **Step 1: Testes (falhando)** — soma de evidências com valores exatos (caso: candidato via import unresolved = 0.45×0.5=0.225); tie-break por origin; cap 1.0; C3 vetores; METHOD_OVERRIDES 0.9/0.7 e Rust 0.5/null; METHOD_IMPLEMENTS 1.0/0.7.
- [ ] **Step 2: RED** — tee `/tmp/sp3-t11-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN.**
- [ ] **Step 5: Commit** — `feat(ingest): resolvedor evidence-weighted e fase MRO de metadados com C3`

---

### Task 12: Integração — pipeline, report, CLI, verificação do store

**Files:**
- Modify: `crates/ingest/src/pipeline.rs` (orquestração das fases novas — ordem I1)
- Modify: `crates/ingest/src/build.rs` (REMOÇÃO do CALLS same-file do SP1 — supersedido)
- Modify: `crates/cli/src/main.rs` (novos contadores no texto)
- Modify (se necessário): `crates/store/src/schema.rs` (cobertura de pares)

**Ordem de fases no `analyze` (contrato I1):** scan → structure → parse (fatos enriquecidos) → path-resolution → finalize bindings → scope trees → heranças (pre-emit) → dispatch index → receiver-bound → free-call → lookup genérico → arestas IMPORTS → mro_meta → build final.
**Report novo:** `imports_resolved`, `imports_unresolved`, `calls_suppressed_ambiguous`, `refs_unresolved` (substitui semântica de `unresolved_calls`; `calls_without_enclosing` passa a contar usos do File-fallback). `edges_by_type` passa a listar os tipos novos automaticamente.
**Store:** verificar que TODOS os pares (from,to) emitidos existem no produto de `REL_PAIRS` (teste: para cada aresta emitida nas fixtures, o par de tabelas existe no DDL). Property já é tabela-símbolo do SP2 — esperado cobrir; se faltar par, adicionar em `REL_PAIRS` + atualizar contagem do teste de DDL do store.
**Fases liberam memória:** facts/escopos de um arquivo podem ser dropados após a emissão? NO SP3, manter simples: liberar `ScopeTree`/refs após os passes (antes do persist), medindo na aceitação; otimização por SCC só se o orçamento estourar.

- [ ] **Step 1: Testes (falhando)** — teste de integração `analyze` numa fixture multi-arquivo (Python + TS): CALLS cross-file presente com confidence 0.85/reason import-resolved; IMPORTS 1.0; EXTENDS 0.85; METHOD_OVERRIDES presente; contadores novos no report; **contrato I1** (aresta que só o lookup genérico acharia não é duplicada pelos passes).
- [ ] **Step 2: RED** — tee `/tmp/sp3-t12-red.txt`.
- [ ] **Step 3-4: Implementar + GREEN** — `cargo test` workspace COMPLETO em background (compila lbug); CLI persist_cli tests devem seguir passando.
- [ ] **Step 5: Commit** — `feat(ingest): pipeline de resolução integrada ao analyze com report estendido`

---

### Task 13: Fixtures de oráculo + golden counts do GitNexus real

**Files:**
- Create: `crates/ingest/tests/fixtures-sp3/<cenario>/...` (fixtures pequenas versionadas)
- Create: `crates/ingest/tests/fixtures-sp3/goldens/<cenario>.json` (contagens extraídas do GitNexus)
- Create: `crates/ingest/tests/oracle.rs` (harness de comparação)

**Cenários (1 diretório-fixture cada):** imports-basicos (named/alias/namespace/relativo, Python+TS), wildcard-reexport (TS export-from + Python `import *`), shadowing (local sombreia import), heranca-simples, heranca-diamante (Python — MRO), metodos-herdados (chamada resolve no ancestral), toplevel-calls (File-fallback), construtores, ciclo-imports, rust-basico (use/impl/struct).

**Extração de goldens (manual, documentada no próprio arquivo golden):** para cada fixture, rodar `gitnexus analyze --force` nela e extrair via `gitnexus cypher`:
```
MATCH (n) RETURN label(n), COUNT(*)                      → nodes por label
MATCH ()-[r:CodeRelation]->() RETURN r.type, COUNT(*)    → arestas por type
MATCH ()-[r:CodeRelation {type:'CALLS'}]->() RETURN r.reason, COUNT(*)  → CALLS por reason
```
Gravar JSON golden com: contagens + versão do gitnexus (`gitnexus --version`, hoje 1.6.8) + data. **Goldens são commitados** — o teste `oracle.rs` NÃO roda o gitnexus (compara cartoengram vs golden estático).

**Harness:** para cada cenário: `analyze(fixture)` → compara nodes por label (EXATO, com lista de exceções documentadas por cenário se o oráculo tiver label fora do nosso escopo) e CALLS (±5%); IMPORTS/EXTENDS/IMPLEMENTS exatos. Divergência fora da tolerância = teste falha com diff legível.

- [ ] **Step 1:** Escrever fixtures + rodar gitnexus + capturar goldens (background; documentar qualquer surpresa do oráculo no relatório).
- [ ] **Step 2: RED** — harness contra goldens ANTES de ajustes finos: divergências reais aparecem; cada uma é analisada (bug nosso → fix; comportamento fora de escopo → exceção documentada no golden com justificativa).
- [ ] **Step 3: GREEN** — todos os cenários dentro da tolerância; exceções justificadas por escrito.
- [ ] **Step 4: Commit** — `test(ingest): fixtures de oráculo com golden counts do GitNexus 1.6.8`

---

### Task 14: Aceitação SP3

**Files:**
- Create: `docs/superpowers/specs/2026-07-08-sp3-aceitacao.md`

Sem código novo. Pré-condição: Tasks 1-13 concluídos, tree limpa, `cargo build --release` (background).

- [ ] **Step 1:** O5: resultado do harness de oráculo (Task 13) resumido — cenários, exatos, ±5%, exceções.
- [ ] **Step 2:** Stress: `analyze` nos 5 repos do bench (background) — zero crash (O2 parcial), RSS de pico por repo; **critério: GitNexus corpus ≤ 1GB**.
- [ ] **Step 3:** Re-corrida `cartoengram-bench --out docs/superpowers/specs/2026-07-08-sp3-bench-resultados.md` (background) — novo perfil documentado (gap de escopo menor; nota de que a ressalva metodológica do bench precisa ser ATUALIZADA num follow-up, pois MRO/imports/CALLS cross-file agora existem — registrar como pendência, não editar o bench neste SP).
- [ ] **Step 4:** Números de resolução no GitNexus corpus: CALLS cross-file emitidas, imports resolved/unresolved, suppressed, File-fallback count (fecha a análise dos 136k do SP1).
- [ ] **Step 5:** Doc de aceitação (máquina, commit, PASS/FAIL honesto por critério) + commit `docs(sp3): resultados de aceitação`.

---

## Self-Review (executado na escrita do plano)

1. **Cobertura do design:** §2 decisões → Global Constraints + Tasks 9-11 (RFC integral), Task 11 (MRO dual), Task 4 (caller fallback), tabela §5.4 → testes de contrato em 9/10/11; §4 escopo → Tasks 2-4 (captura), 5-6 (imports), 7 (heranças), 8-10 (dispatch/CALLS/ACCESSES/fan-out), 11 (fallback + MRO meta), 12 (integração/report), 13 (O5), 14 (aceitação); §3 errata → constraint de fidelidade; §5.6 memória → Task 12 (liberação) + Task 14 (medição ≤1GB); §6 validação → Task 13 espelha os 4 passos.
2. **Placeholder scan:** strings exatas de `reason` de heranças (Task 7) e detalhes de default-import TS (Task 2) mandam conferir o oráculo e FIXAR nos testes — investigação dirigida com fonte apontada, não TBD solto. Goldens dependem de rodar o gitnexus real (Task 13 Step 1, manual e documentado). `EdgeType` confirmado completo (nenhuma variante nova).
3. **Consistência de tipos:** `RefSite`/`ImportFact` (T1) consumidos por T2-T4; `ScopeTree` (T4) por T7/T9/T10/T11; `PathResolution` (T5) por T6; `ImportGraphOutput` (T6) por T4 (bindings de módulo)/T12; `HeritageOutput.parents` (T7) por T8; `DispatchIndex` (T8) por T9/T11; `handled` (T7/T9/T10) por T11 — contrato I2 explícito. Colisão prevista e resolvida: golden test JSONL do SP1 muda com Property novo (T3 Step 4 documenta); `build.rs` CALLS antigo removido só na T12 (fases anteriores não quebram o analyze).
4. **Riscos do design §7 → plano:** captura 5-linguagens dividida em 3 tasks (T2/T3/T4) com vetores por linguagem; MRO dual separado (T8 dispatch vs T11 metadados); orçamento de memória medido (T14) com plano B (liberação por fase, T12); tsconfig paths → HandledUnresolved (T5); pin do gitnexus nos goldens (T13).
