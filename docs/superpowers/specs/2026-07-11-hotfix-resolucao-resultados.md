# Hotfix — Resolução NodeNext + re-export nomeado + HAS_METHOD/HAS_PROPERTY: Resultados

**Data:** 2026-07-11 · **Plano:** [2026-07-11-hotfix-resolucao-nodenext-hasmethod.md](../plans/2026-07-11-hotfix-resolucao-nodenext-hasmethod.md)
**Origem:** [pontos-abertos-pos-sp5.md](../../status/pontos-abertos-pos-sp5.md) §1.1 e §1.2

## Veredicto: os dois itens CORRIGIDOS + 1 bug de engine descoberto e contornado

## 1. Causa-raiz do §1.1 era MAIOR que o registrado (achado da investigação)

O `checkStaleness` sem callers (aceitação SP4) foi atribuído ao re-export nomeado — mas a
investigação encontrou a causa-raiz ANTES dele: **a resolução de path TS/JS não mapeava
specifier `.js` para arquivo `.ts`** (ESM/NodeNext — o estilo de TODOS os imports internos
do GitNexus). `by_stem("dir/x.js")` nunca casava com a chave `"dir/x"` → todo import
interno caía em `HandledUnresolved`. O mecanismo de re-export nomeado (captura no parser +
Tarjan/fixpoint do SP3 + fallback recursivo do hotfix wildcard) **já estava correto** — o
teste ponta a ponta passou de primeira após o fix de path (incluindo a variante com alias).

**Fix:** `nodenext_stem` em `imports/paths.rs` — specifier com `.js`/`.mjs`/`.cjs` que não
resolve exato tenta o stem sem a extensão (cadeias `.ts`/`.tsx`/`.js`, `.mjs`→`.mts`…,
`.cjs`→`.cts`…). O lookup exato continua vencendo quando o `.js` literal existe.

### Impacto medido no GitNexus real (2.371 files)

| Métrica | Antes (baseline SP5) | Depois | Δ |
|---|---:|---:|---|
| Imports resolvidos | 765 | **7.700** | **10×** |
| Imports não resolvidos | 13.194 | 6.259 (bare/node_modules, esperado) | −53% |
| Arestas totais | 37.236 | **61.621** | **+65%** |
| CALLS | ~22k | **40.521** | ~+80% |
| IMPORTS (arestas) | ~765 | 4.594 | 6× |
| Embeddings | — | 24.795 preservados (reuso por hash intacto) | ✓ |

O falso-negativo original: `context`/`impact` de `checkStaleness` agora mostram **7 CALLS
entrantes / 3 callers únicos** (incluindo `getContextResource @ resources.ts` — exatamente
o caller via re-export nomeado que a aceitação SP4 documentou como perdido).

## 2. §1.2 — HAS_METHOD/HAS_PROPERTY emitidos

Emissor por **span-containment no mesmo arquivo** (`build.rs::emit_membership`): cada
`Method`/`Constructor` liga ao MENOR def container (`Class`/`Struct`/`Interface`/`Trait`/
`Enum`) que o contém; `Property` idem com HAS_PROPERTY. **Rust**: métodos vivem em blocos
`impl` (irmãos do struct, sem containment) — o fallback resolve o `self_name` do
`ImplBlock` (mesmo mapeamento do dispatch SP3) e ancora no TIPO (nunca no Impl; sem tipo
resolvível → sem aresta). `confidence=100, reason="structure"`.

- GitNexus real: **1.715 HAS_METHOD + 420 HAS_PROPERTY**.
- `trace` Classe→Método funcionando via protocolo real: `LocalBackend` → `rename` em 2
  hops com edge `HAS_METHOD` (a travessia já existia desde o SP4 esperando a aresta).
- `context` de `LocalBackend`: 69 métodos em `outgoing.has_method`.
- Golden do ingest: +5 arestas, exatamente as esperadas (Greeter→greet PY, App→run JS,
  Registry→register TS, Engine→tick via impl e Engine→count Property em Rust).

## 3. Bug do engine lbug 0.18 descoberto e contornado (não previsto no plano)

Na validação real, o `impact` de checkStaleness reportava `directCount=1` com o `context`
mostrando 3 callers únicos. Isolamento por queries discriminantes no índice real:

- `WHERE ... AND r.type = 'CALLS'` (igualdade) → **correto**.
- `WHERE ... AND r.type IN ['CALLS']` → **bindings corrompidos**: todas as rows voltam
  com o MESMO nó de origem (o predicado `IN` sobre propriedade de REL no scan multi-pair
  de `CodeRelation` quebra o binding do nó não-ancorado).
- Pattern inline `[r:CodeRelation {type: 'CALLS'}]` → **correto**.
- **Não reproduz em fixtures pequenas** (testado com 4 callers de 3 tabelas distintas —
  passa): dependente de dados/escala; o gatilho preciso do engine não foi determinado.

**Workaround aplicado** em `impact::expand_level` e no BFS do `trace`: uma query POR TIPO
com pattern inline, lote unido e reordenado por uid antes do dedup (determinismo
preservado). `context` e `direct_callers` já não usavam `IN` em propriedade de rel.
Regra registrada no código: **nunca `r.type IN [...]` em WHERE sobre CodeRelation**.

Pós-workaround (protocolo MCP real): `impact` upstream de checkStaleness →
`directCount=3, totalCount=4` ✓.

## 4. Validações

- Suite completa do workspace verde (35 suites) com o golden atualizado (+5 arestas
  justificadas) e o novo teste de regressão `reexport_named` (CALLS através de barrel
  nomeado com extensão `.js` e com alias, `imports_unresolved == 0`).
- Novo teste de integração do impact com múltiplos callers de tabelas distintas
  (regressão funcional do bug de engine — ainda que a fixture não o dispare, trava o
  comportamento correto).
- Re-analyze do GitNexus: embeddings 100% preservados (o texto dos chunks não muda com
  resolução) — o custo do hotfix para índices existentes é um `analyze` normal (~14 s).

## Débitos que este hotfix NÃO cobre (permanecem registrados)

- §1.3 barrel-fallback em heritage/lookup (não exercitado — o repro passou sem ele).
- §1.4 scoped-call Rust; §1.5 dedup (caller,target); §1.6 type-annotation.
- Gatilho exato do bug de `IN` no engine (reportável ao upstream do LadybugDB quando
  houver repro mínimo; por ora o workaround elimina a classe inteira de uso).
