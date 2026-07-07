# SP2 — Resultados de aceitação (persistência LadybugDB)

## Máquina

- CPU: AMD Ryzen 7 5700G with Radeon Graphics
- nproc: 8
- RAM: 98 GiB total (~86 GiB disponível no momento do teste)
- Toolchain: rustc 1.93.1, cargo 1.93.1

## Commit avaliado

- Branch: `sp2-persistencia-ladybugdb`
- SHA: `4703455b954934f781474b6a35980b334941177e`
- Binário: `target/release/cartoengram` (build limpa, 32.42s)

## Critério 1 — Persist adiciona < 10 s ao GitNexus

Comando: `/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json`

Baseline SP1 (sem persistência, mesmo repo): wall 1.12 s (docs/superpowers/specs/2026-07-06-sp1-aceitacao.md).

**Atualizado (re-medido após o fix de `buffer_pool_size`/`max_num_threads`, ver `.superpowers/sdd/task-7-fix-report.md` §Fix 2).** `max_num_threads(2)` (reduzido do auto-detect de 8 cores, parte do fix de RSS) poderia em tese desacelerar o `COPY` bulk por ter menos paralelismo; re-medido para confirmar que criterio 1 continua válido.

| Métrica | Valor ANTES (`SystemConfig::default()`, 1ª execução) | Valor DEPOIS (buffer_pool 160MiB + 2 threads, 1ª execução) | Valor DEPOIS (2ª execução / re-persist) | Alvo | Veredito |
|---|---|---|---|---|---|
| Wall time total (`time -v` Elapsed) | 3.68 s | 3.05 s | 3.09 s | — | informativo |
| `persist_ms` (self-reportado no JSON) | 2 813 ms | 2 254 ms | 2 268 ms | — | informativo |
| `persist_ms` isolado | 2.813 s | 2.254 s | 2.268 s | < 10 s | **PASS** |

**Veredito critério 1: PASS (confirmado pós-fix).** Reduzir `max_num_threads` para 2 não degradou o tempo de persistência — `persist_ms` pós-fix (≈2.25–2.27s) ficou até levemente melhor que o valor pré-fix (2.813s), dentro da variância normal de execução. Continua muito abaixo do limite de 10s.

## Critério 2 — Peak RSS < 500 MB

**Atualizado (fix de follow-up, mesma branch, commit posterior).** A causa (buffer pool do `lbug` auto-dimensionado pela RAM do host) identificada no Task 7 original foi corrigida em `crates/store/src/lbug_store.rs`: `Database::new` agora usa `SystemConfig::default().buffer_pool_size(160 MiB).max_num_threads(2)` em vez de `SystemConfig::default()`. Ver `.superpowers/sdd/task-7-fix-report.md` para o processo completo de calibração (64MiB e 128MiB falharam com "Buffer manager exception: Unable to allocate memory" durante o `COPY`; 160MiB foi o menor valor que completou com sucesso).

| Métrica | Valor medido ANTES (1ª execução, `SystemConfig::default()`) | Valor medido DEPOIS (1ª execução, `buffer_pool_size(160MiB)` + `max_num_threads(2)`) | Alvo | Veredito |
|---|---|---|---|---|
| Peak RSS (`time -v` Maximum resident set size) | 685 592 KB (≈ 702.05 MB / 669.5 MiB) | 420 836 KB (≈ 430.9 MB / 411.0 MiB) | < 524 288 000 B (500 MB) | **PASS** |
| `peak_rss_bytes` (self-reportado no JSON) | 702 046 208 B | 430 936 064 B | — | consistente com `time -v` em ambos os casos |
| `report.mem.total_bytes` (memória do grafo em RAM, auto-relatada) | 3 762 968 B (≈ 3.6 MB) | 3 762 968 B (≈ 3.6 MB) | — | inalterado (grafo em si não mudou) |

Segunda execução (re-persist, índice já existente) DEPOIS do fix: Peak RSS = 395 968 KB (≈ 405.5 MB) — consistente com a 1ª execução, sem regressão.

**Veredito critério 2: PASS.** Com `buffer_pool_size` explícito de 160 MiB e `max_num_threads(2)` (em vez do auto-detect de ambos, que escalava com a RAM/CPUs do host), o pico de RSS caiu de ≈702 MB para ≈411–431 MB, dentro do orçamento de 500 MB com ≈70–90 MB de margem. Testado em 6 execuções distintas (com e sem índice pré-existente) com RSS variando entre ≈385 MB e ≈431 MB — nenhuma excedeu o orçamento.

Nota histórica (causa raiz original, achado do Task 7): `crates/store/src/lbug_store.rs:116` chamava `Database::new(&tmp_db, SystemConfig::default())`. O campo `buffer_pool_size` do `SystemConfig` do crate `lbug` (`~/.cargo/registry/.../lbug-0.18.0/src/database.rs`) tem default `0`, documentado como "Defaults to an auto-detected size" — o buffer pool era dimensionado a partir da RAM da máquina hospedeira (98 GiB), não do tamanho real do grafo (DB final ~51 MB em disco).

## Estatísticas de persistência (ambas execuções)

| Métrica | 1ª execução | 2ª execução (re-persist) |
|---|---|---|
| `nodes_copied` | 13 154 | 13 154 |
| `edges_copied` | 22 253 | 22 253 |
| `csv_bytes` | 34 572 958 (≈33.0 MiB) | 34 572 958 (≈33.0 MiB) |
| `db_bytes` | 53 243 904 (≈50.78 MiB) | 53 198 848 (≈50.74 MiB) |
| `du -sh .cartoengram` (após execução) | 51 M | 51 M |

`du -sh ~/apps/community/GitNexus/.cartoengram` = **51M** (contém apenas `cartoengram.json` + arquivo `lbug`; os CSVs temporários usados no `COPY` não sobrevivem ao swap).

## Critério 3 — 3 queries Cypher manuais (prova "consultável via Cypher", critério M1)

Executadas via teste ad-hoc Rust usando o crate `lbug` diretamente (`Connection`/`Database`, mesma API validada no spike do Task 1), apontado para `~/apps/community/GitNexus/.cartoengram/lbug`. Arquivo de teste foi **deletado após uso** (não commitado) — ver `.superpowers/sdd/task-7-report.md` para o código completo usado.

**Query 1 — contagem de Functions:**
```cypher
MATCH (f:Function) RETURN COUNT(*)
```
Resultado: `[Int64(6546)]` — bate exatamente com `nodes_by_label` do JSON de `analyze` (`Function: 6546`).

**Query 2 — um caminho CALLS:**
```cypher
MATCH (a:Function)-[r:CodeRelation]->(b:Function)
WHERE r.type = 'CALLS'
RETURN a.name, r.type, b.name LIMIT 1
```
Resultado: `[String("raw"), String("CALLS"), String("cap")]` — função `raw` chama função `cap`.

**Query 3 — content de um símbolo conhecido:**
```cypher
MATCH (f:Function) RETURN f.name, f.filePath, f.content
ORDER BY f.name LIMIT 1
```
Resultado:
- `name` = `"Accented"`
- `filePath` = `"gitnexus/test/fixtures/lang-resolution/configurable-fetch-wrapper/pages/Accented.tsx"`
- `content` (200 primeiros chars) = `"export default function Accented() {\n  const load = async () => {\n    const res = await cafédoRequest('/api/things');\n    return res;\n  };\n  return null;\n}"`

**Veredito critério 3: PASS.** As 3 queries executam com sucesso contra a DB persistida e retornam dados reais e consistentes com o índice em memória (contagem de Functions bate; CALLS resolve um par real; `content` recupera o código-fonte original do símbolo).

## Critério 4 — `cartoengram list` mostra o repo

Comando: `./target/release/cartoengram list`

```
NAME      PATH                                  COMMIT    FILES/NODES/EDGES  INDEXED AT
GitNexus  /home/junior/apps/community/GitNexus  187c162    2371/13154/22253  2026-07-07T20:26:45Z
```

Registro global em `~/.cartoengram/registry.json`. **Veredito: PASS.**

## Critério 5 — segundo `analyze` no mesmo repo (re-persist / swap em índice quente)

Comando: `/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json` (executado novamente, sem limpar estado anterior).

| Métrica | Valor ANTES (`SystemConfig::default()`, 2ª execução / re-persist) | Valor DEPOIS (buffer_pool 160MiB + 2 threads, 2ª execução / re-persist) |
|---|---|---|
| Exit status | 0 | 0 |
| Wall time | 4.21 s | 3.09 s |
| `persist_ms` | 3 342 ms | 2 268 ms |
| Peak RSS | 670 944 KB (≈687.05 MB) | 388 599 808 B (≈388.6 MB) |
| `nodes_copied` / `edges_copied` | 13 154 / 22 253 (idêntico à 1ª execução) | 13 154 / 22 253 (idêntico à 1ª execução) |
| `cartoengram list` após 2ª execução | 1 única linha `GitNexus`, `INDEXED AT` atualizado para `2026-07-07T20:27:13Z` (sem duplicação de entrada) | 1 única linha `GitNexus`, `INDEXED AT` atualizado (sem duplicação de entrada) |

Ver critérios 1 e 2 acima para o processo completo de calibração (`buffer_pool_size(160MiB)` + `max_num_threads(2)`) e para os números da 1ª execução antes/depois.

**Veredito critério 5: PASS (confirmado pós-fix).** O segundo `analyze` completou com exit 0 tanto antes quanto depois do fix de `buffer_pool_size`/`max_num_threads`, sem erro, fez swap sobre o índice já persistido (mesmas contagens de nós/arestas em ambos os casos), e o registro global foi atualizado in-place (upsert, não duplicado). Pós-fix, `persist_ms` e peak RSS da 2ª execução caíram na mesma proporção observada na 1ª execução (critérios 1 e 2), sem regressão no comportamento de swap/upsert.

## Veredito final

| Critério (spec §8) | Veredito | Nota |
|---|---|---|
| Persist adiciona < 10 s ao GitNexus | **PASS** (confirmado pós-fix) | Antes: persist_ms 2.813s (1ª) / 3.342s (2ª). Depois (buffer_pool 160MiB + max_num_threads(2)): persist_ms 2.254s (1ª) / 2.268s (2ª) — reduzir threads não degradou o tempo |
| Peak RSS < 500 MB | **PASS** (após fix) | Antes: ≈702 MB (1ª execução) / ≈687 MB (2ª) — causa: `buffer_pool_size` auto-detectado do lbug proporcional à RAM da máquina (98 GiB). Depois: ≈431 MB (1ª execução) / ≈405 MB (2ª), com `buffer_pool_size(160 MiB)` + `max_num_threads(2)` explícitos — ver `.superpowers/sdd/task-7-fix-report.md` |
| 3 queries Cypher manuais provam "consultável via Cypher" (M1) | **PASS** | COUNT Function, caminho CALLS, content de símbolo — todas retornam dados reais e consistentes |
| `cartoengram list` mostra o repo | **PASS** | 1 linha, dados corretos, registro global em `~/.cartoengram/registry.json` |
| Segundo `analyze` (re-persist/swap em índice quente) sem erro | **PASS** | exit 0, contagens idênticas, registro atualizado sem duplicação |

**Resultado geral do SP2 (após fix de follow-up): 5/5 critérios PASS.** A funcionalidade de persistência funciona corretamente (swap atômico, metadata, registry, queries Cypher reais, custo de tempo desprezível) e, após limitar `buffer_pool_size` (160 MiB) e `max_num_threads` (2) explicitamente em `SystemConfig` (em vez do auto-detect proporcional à RAM/CPUs do host), **o orçamento de memória de < 500 MB também é respeitado** (peak RSS ≈385–431 MB medido em múltiplas execuções). Detalhes do fix, calibração de `buffer_pool_size` e reverificação de correção (testes + 3 queries Cypher) em `.superpowers/sdd/task-7-fix-report.md`.
