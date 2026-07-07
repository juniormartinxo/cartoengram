# SP2 — Resultados de aceitação (persistência LadybugDB)

## Máquina

- CPU: AMD Ryzen 7 5700G with Radeon Graphics
- nproc: 8
- RAM: 98 GiB total (~86 GiB disponível no momento do teste)
- Toolchain: rustc 1.93.1, cargo 1.93.1

## Commit avaliado

- Branch: `sp2-persistencia-ladybugdb`
- SHA: `4703455b954934f781474b6a35980b334941177`
- Binário: `target/release/cartoengram` (build limpa, 32.42s)

## Critério 1 — Persist adiciona < 10 s ao GitNexus

Comando: `/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json`

Baseline SP1 (sem persistência, mesmo repo): wall 1.12 s (docs/superpowers/specs/2026-07-06-sp1-aceitacao.md).

| Métrica | Valor medido (1ª execução) | Alvo | Veredito |
|---|---|---|---|
| Wall time total (`time -v` Elapsed) | 3.68 s | — | informativo |
| `persist_ms` (self-reportado no JSON) | 2 813 ms (2.813 s) | — | informativo |
| Delta vs. baseline SP1 sem persist (3.68 − 1.12) | ≈ 2.56 s | < 10 s | **PASS** |
| `persist_ms` isolado | 2.813 s | < 10 s | **PASS** |

**Veredito critério 1: PASS.** O custo de persistência (medido tanto pelo `persist_ms` interno quanto pelo delta de wall-time contra o baseline SP1 sem persistência) é ≈2.6–2.8 s, muito abaixo do limite de 10 s.

## Critério 2 — Peak RSS < 500 MB

| Métrica | Valor medido (1ª execução) | Alvo | Veredito |
|---|---|---|---|
| Peak RSS (`time -v` Maximum resident set size) | 685 592 KB (≈ 702.05 MB / 669.5 MiB) | < 524 288 000 B (500 MB) | **FAIL** |
| `peak_rss_bytes` (self-reportado no JSON) | 702 046 208 B | — | consistente com `time -v` (685592×1024 = 702046208, bate exato) |
| `report.mem.total_bytes` (memória do grafo em RAM, auto-relatada) | 3 762 968 B (≈ 3.6 MB) | — | irrelevante frente ao RSS do processo |

**Veredito critério 2: FAIL.** O pico de RSS medido (≈702 MB) excede o orçamento de 500 MB em ≈40%, e é ≈11.7× maior que o baseline SP1 sem persistência (≈60 MB). A persistência **quebra o orçamento de memória do SP1**.

Nota de causa provável (apenas investigação, nenhuma mudança de código feita neste task): `crates/store/src/lbug_store.rs:116` chama `Database::new(&tmp_db, SystemConfig::default())`. O campo `buffer_pool_size` do `SystemConfig` do crate `lbug` (`~/.cargo/registry/.../lbug-0.18.0/src/database.rs`) tem default `0`, documentado como "Defaults to an auto-detected size" — ou seja, o buffer pool do LadybugDB é dimensionado automaticamente a partir da RAM da máquina hospedeira (98 GiB neste caso), não do tamanho real do grafo (DB final tem ~51 MB em disco). Isso é consistente com o RSS medido ser ~700 MB independentemente do grafo ser pequeno (13 154 nós / 22 253 arestas). Não foi feita nenhuma alteração de código para isso (fora de escopo deste task de aceitação); registrado como achado para follow-up (provável necessidade de configurar `buffer_pool_size` explícito em task futuro).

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

| Métrica | Valor |
|---|---|
| Exit status | 0 |
| Wall time | 4.21 s |
| `persist_ms` | 3 342 ms |
| Peak RSS | 670 944 KB (≈687.05 MB) |
| `nodes_copied` / `edges_copied` | 13 154 / 22 253 (idêntico à 1ª execução) |
| `cartoengram list` após 2ª execução | 1 única linha `GitNexus`, `INDEXED AT` atualizado para `2026-07-07T20:27:13Z` (sem duplicação de entrada) |

**Veredito critério 5: PASS.** O segundo `analyze` completou com exit 0, sem erro, fez swap sobre o índice já persistido (mesmas contagens de nós/arestas), e o registro global foi atualizado in-place (upsert, não duplicado).

## Veredito final

| Critério (spec §8) | Veredito | Nota |
|---|---|---|
| Persist adiciona < 10 s ao GitNexus | **PASS** | persist_ms 2.813s (1ª) / 3.342s (2ª); delta de wall ≈2.56s vs. baseline SP1 |
| Peak RSS < 500 MB | **FAIL** | ≈702 MB (1ª execução), ≈687 MB (2ª); ≈11.7× o baseline SP1 sem persistência (≈60 MB); provável causa: `buffer_pool_size` auto-detectado do lbug proporcional à RAM da máquina (98 GiB), não ao tamanho do grafo |
| 3 queries Cypher manuais provam "consultável via Cypher" (M1) | **PASS** | COUNT Function, caminho CALLS, content de símbolo — todas retornam dados reais e consistentes |
| `cartoengram list` mostra o repo | **PASS** | 1 linha, dados corretos, registro global em `~/.cartoengram/registry.json` |
| Segundo `analyze` (re-persist/swap em índice quente) sem erro | **PASS** | exit 0, contagens idênticas, registro atualizado sem duplicação |

**Resultado geral do SP2: 4/5 critérios PASS, 1/5 FAIL (peak RSS).** A funcionalidade de persistência funciona corretamente (swap atômico, metadata, registry, queries Cypher reais, custo de tempo desprezível), mas **o orçamento de memória do SP1 (< 500 MB) é violado** pela execução com persistência, aparentemente devido ao dimensionamento automático do buffer pool do `lbug` em função da RAM do host em vez do tamanho dos dados. Recomenda-se follow-up para configurar `buffer_pool_size` explicitamente em `SystemConfig` (fora de escopo deste task de aceitação, que não introduz código novo).
