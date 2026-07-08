# SP-Bench — Aceitação

**Status:** corrida real executada · **Data:** 2026-07-07
**Máquina:** Jarvis · Linux 6.6.87.2-microsoft-standard-WSL2 x86_64 · 8 vCPUs · 98GiB RAM (WSL2)
**Commit:** `1aa0d63` (branch `worktree-sp-benchmark`)
**Binários:** `cartoengram` (`~/.cargo/bin`, build local desta branch) · `gitnexus@1.6.8` (`~/.local/bin`)
**Comando:** `cartoengram-bench --out docs/superpowers/specs/2026-07-07-sp-benchmark-resultados.md`

## 1. Critério de saída (plano, Task 6)

> Sucesso = números reais dos dois lados (ou crash capturado como status), com a ressalva metodológica presente.

**PASS.** A corrida produziu números reais para 4/5 repos nos dois lados, capturou corretamente 1 crash como status (do próprio `cartoengram`, não do GitNexus — ver §3), e a ressalva metodológica está presente no rodapé do relatório (texto e markdown).

## 2. Resultados (tabela completa em [2026-07-07-sp-benchmark-resultados.md](2026-07-07-sp-benchmark-resultados.md))

| repo | arquivos-fonte | cartoengram wall/RSS/status | gitnexus wall/RSS/status | ganho (wall/RSS) |
|---|---|---|---|---|
| GitNexus | 3612 | 3.0s / 398MB / ok | 59.9s / 4243MB / ok | **19.7x / 10.6x** |
| zellij | 320 | 3.7s / 438MB / **crash** | 72.0s / 2917MB / ok | — |
| d3 | 28 | 0.9s / 206MB / ok | 6.3s / 758MB / ok | **7.2x / 3.7x** |
| echarts | 819 | 1.9s / 335MB / ok | 26.9s / 2022MB / ok | **13.8x / 6.0x** |
| claude-code | 1902 | 3.1s / 386MB / ok | 44.4s / 2696MB / ok | **14.1x / 7.0x** |

Onde ambos concluíram: **7.2x–19.7x mais rápido**, **3.7x–10.6x menos RSS de pico**. A tese estrutural que originou o projeto (Rust vs Node/V8) se confirma com números reais, não só na fixture do SP1.

## 3. Achado central: cartoengram crashou no zellij (não o GitNexus)

Ironicamente, nesta corrida quem crashou foi o **cartoengram**, não o GitNexus:

```
erro: persistindo índice: COPY `Method` FROM '.../zellij/.cartoengram/tmp-552859-1783468696341.csv/nodes/Method.csv':
Query execution failed: Buffer manager exception: Unable to allocate memory!
The buffer pool is full and no memory could be freed!
```

- **Causa conhecida, já documentada em memória do projeto**: `BUFFER_POOL_SIZE_BYTES` (160 MiB) foi calibrado empiricamente no SP2 contra o corpus do GitNexus (~450k LOC, tabelas JS/TS/Python). zellij é um projeto Rust; o `analyze` (fase de ingest, em memória) não crashou — só a fase de `persist` (COPY bulk no lbug) — sugerindo que a distribuição de linhas por tabela em código Rust (provavelmente a tabela `Method`, por `impl`/traits) excede o que o buffer de 160 MiB comporta neste padrão de dados, mesmo com um repositório MENOR em contagem de arquivos (320) que GitNexus (3612) ou claude-code (1902), que passaram sem problema.
- **A proteção de atomic swap do SP2 funcionou corretamente**: o crash aconteceu ANTES do passo de swap (durante COPY, dentro do `tmp-<nonce>`). Nenhum `lbug/` corrompido foi criado; sobrou apenas um `tmp-552859-1783468696341` + `tmp-552859-1783468696341.csv/` órfãos em `~/apps/community/zellij/.cartoengram/`, que o próximo `persist` bem-sucedido limpa automaticamente (comportamento já coberto pelo teste `failed_persist_preserves_previous_index` do SP2).
- **O bench capturou isso exatamente como projetado**: `status: crash`, sem abortar a corrida do corpus (linha 27 do output), validando a Global Constraint "crash é resultado, não erro do bench" — só que o lado que crashou foi o nosso, não o oráculo. Isso é, em si, um resultado valioso do benchmark: ele expôs um limite real de escala do SP2 que a fixture do SP1 (60MB pico) e o GitNexus real (450k LOC, que passou) não expunham.
- **Não corrigido nesta SP** — Task 6 é doc-only por desenho do plano. Fica registrado aqui como achado a escalar para o usuário decidir prioridade (provável candidato a hotfix rápido: tornar `BUFFER_POOL_SIZE_BYTES` configurável via env, ou recalibrar para cima com folga maior).

## 4. Nota honesta sobre o d3

Além da ressalva metodológica geral (MRO/imports/heranças/CALLS cross-file/communities/processes), o d3 tem uma causa ADICIONAL e específica para o gap de nós (69 cartoengram vs 1779 GitNexus): o repositório do d3 é dominado por documentação — **119 arquivos `.md`** e **21 `.vue`** (site de docs) rastreados no git, contra só **11 arquivos `.js`** de código-fonte real. O GitNexus parece indexar esses arquivos de documentação (nós de Section, conforme seu schema baseline); o cartoengram (5 linguagens: Python/TypeScript/TSX/JavaScript/Rust) não parseia markdown nem Vue, e portanto nunca veria esses nós, independente do estágio de SPs futuros. Isso não é uma lacuna a fechar no roadmap atual (SP3-SP6 não incluem suporte a Markdown/Vue) — é uma característica genuína do escopo de linguagens do porte.

## 5. Sobre a motivação original do projeto (16GB heap floor, crashes)

Nesta corrida específica, o **GitNexus não crashou em nenhum dos 5 repos** — RSS de pico variou entre 758MB (d3) e 4,24GB (GitNexus, o maior corpus). Isso é menor que o "piso de 16GB de heap" que motivou a investigação original (`cartoengram-project-state.md`). Leitura honesta: os relatos de colegas e os crashes documentados no histórico do GitNexus provavelmente refletem outras condições não reproduzidas por este benchmark — `--embeddings` habilitado, uso continuado via MCP server (acúmulo de estado entre chamadas, não um único `analyze --force`), ou repositórios ainda maiores que os 5 usados aqui. O ganho estrutural de memória (3.7x–10.6x nesta amostra) já é grande e mensurável mesmo sem reproduzir o pior caso; ele tende a crescer, não encolher, em corpora ainda maiores (efeito visto entre d3→GitNexus: RSS do GitNexus cresce mais rápido que o do cartoengram conforme o repo cresce).

## 6. Reprodução

```bash
cargo build --release
./target/release/cartoengram-bench --repos d3          # piloto rápido (~10s)
./target/release/cartoengram-bench --out <arquivo.md>  # corpus completo (~4min nesta corrida)
```
