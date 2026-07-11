# Hotfix — Resolução NodeNext (.js→.ts) + re-export nomeado + HAS_METHOD/HAS_PROPERTY

**Data:** 2026-07-11 · **Origem:** [pontos-abertos-pos-sp5.md](../../status/pontos-abertos-pos-sp5.md) §1.1 e §1.2 (aprovados pelo usuário; §1.3 opcional avaliado no RED)
**Padrão:** hotfix curto (investigação → plano → TDD → validação no GitNexus real → doc de resultados)

## Achado da investigação (muda a dimensão do §1.1)

O caso documentado na aceitação SP4 (`checkStaleness` com zero callers, atribuído ao
re-export nomeado) tem uma CAUSA-RAIZ anterior: **a resolução de path TS/JS não mapeia
specifier com extensão `.js` para arquivo `.ts`** (estilo ESM/NodeNext, usado pelo GitNexus
em TODOS os imports internos):

- `resolve_ts_js` tenta `exact("src/x.js")` (não existe — o real é `x.ts`) e depois
  `by_stem("src/x.js")` — mas o índice de stems tem a chave `"src/x"` (stem de `x.ts`),
  nunca `"src/x.js"`. Resultado: `HandledUnresolved` para todo import interno do GitNexus.
- Evidência de cascata: `analyze` do GitNexus reporta `imports: resolved=765
  unresolved=13194`. Os 765 resolvidos são os poucos sem extensão; a resolução cross-file
  inteira do repo está subalimentada — o re-export do `checkStaleness` nem chega a ser
  exercitado (o path `'../core/git-staleness.js'` morre antes).
- A captura do parser (`ImportKind::Reexport` com `export_specifier` name/alias) e a
  materialização (Tarjan+fixpoint em `imports/finalize.rs`) JÁ existem e parecem corretas —
  hipótese de trabalho: consertado o path, o re-export nomeado funciona; o teste de
  reprodução decide (se não, fix adicional no mesmo hotfix).

## Escopo

**Entra:**
1. **Fix NodeNext** (`imports/paths.rs`): specifier relativo com extensão `.js`/`.mjs`/`.cjs`
   que não resolve exato → tentar também o stem SEM a extensão (cadeia normal `.ts`/`.tsx`/
   `.js`, que já prioriza corretamente). Aplicado só ao resolvedor TS/JS.
2. **Teste ponta a ponta do re-export nomeado** (com e sem alias, com extensão `.js`):
   CALLS do consumidor até a def real através do barrel — fix adicional apenas se o teste
   ainda falhar após (1).
3. **HAS_METHOD/HAS_PROPERTY emitidos pelo build** (span-containment no mesmo arquivo):
   `Method`/`Constructor` contido no menor def container `Class`/`Struct`/`Interface`/
   `Trait`/`Enum` → `HAS_METHOD`; `Property` contido → `HAS_PROPERTY`. Rust: método dentro
   de `Impl` ancora no TIPO do impl (via `impl_blocks`, mesmo mapeamento do dispatch SP3);
   sem tipo resolvível → sem aresta (nunca ancorar no Impl). `confidence=100`,
   `reason="structure"` (paridade com DEFINES/CONTAINS).
4. Validação no GitNexus real + doc de resultados + atualização dos docs de status.

**Não entra:** §1.3 (barrel-fallback em heritage/lookup) — só se o RED do item 2 o
exercitar de graça; senão permanece registrado. Dedup (caller,target) §1.5; type-annotation
§1.6; tsconfig paths/aliases (bare specifiers seguem `HandledUnresolved`).

## Tasks (TDD, RED capturado verbatim)

- [ ] **Task A — fix NodeNext em paths.rs**: unit repro (`./core.js` → `core.ts`;
  `./legacy.js` literal continua vencendo quando existe; `.mjs`/`.cjs`; `./x.js` sem
  candidato → `HandledUnresolved`) → RED → fix → GREEN.
- [ ] **Task B — repro ponta a ponta do re-export nomeado**: fixture tempdir TS
  (core.ts define; barrel.ts `export { f } from './core.js'`; consumer importa do barrel e
  chama; variante com alias `export { f as g }`) → asserts de CALLS consumer→core.f.
  Se falhar pós-Task A: corrigir (mesmo task). Vira teste de regressão permanente.
- [ ] **Task C — HAS_METHOD/HAS_PROPERTY no build**: teste na fixture de resolução
  (Greeter→greet PY, Registry→register TS, Circle→radius TS Property, Engine→tick via impl
  Rust, Engine→count Property) → RED → emissor por span-containment + impl_blocks → GREEN.
  Ajustar goldens/contagens existentes COM justificativa (novas arestas são o propósito).
- [ ] **Task D — validação GitNexus real + docs**: `analyze` antes/depois (imports
  resolved, CALLS, edges por tipo), `checkStaleness` com callers via tool MCP real,
  `trace` Class→Method funcionando, suite completa verde; doc de resultados
  (`docs/superpowers/specs/2026-07-11-hotfix-resolucao-resultados.md`); atualizar
  `pontos-abertos-pos-sp5.md` (§1.1/§1.2 → resolvidos) e a célula do `trace` no
  `paridade-gitnexus.md`.

## Riscos

| Risco | Mitigação |
|---|---|
| Fix de path muda contagens em MASSA (CALLS/IMPORTS do GitNexus) — testes de contagem quebram | Esperado e desejado: atualizar contagens com números antes/depois REGISTRADOS no doc de resultados (mesmo padrão do hotfix struct-literal) |
| `./x.js` legítimo (arquivo .js real) perde prioridade | O lookup exato roda ANTES do novo fallback — teste cobre |
| HAS_METHOD em containers aninhados (classe dentro de classe) | "Menor container" por span; teste com aninhamento |
| Rust: Impl sem tipo resolvível | Sem aresta (documentado) — nunca inventar âncora |
| Volume novo de arestas estoura algo no persist | Improvável (HAS_METHOD ≪ CALLS); persist do GitNexus re-medido na Task D |
