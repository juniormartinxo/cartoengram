# SP1 — Resultados de aceitação e stress (spec §9)

## Máquina

- CPU: AMD Ryzen 7 5700G with Radeon Graphics
- nproc: 8
- RAM: 98 GiB total (88 GiB free no momento do teste)
- Toolchain: rustc 1.93.1, cargo 1.93.1

## Commit avaliado

- Branch: `sp1-nucleo-indexador`
- SHA: `c73b0e7cce28b5643772d5dab8e0bb001bf59a09`
- Binário: `target/release/cartoengram` (build limpa, sem warnings)

## Critério 1 — Aceitação no GitNexus (O1/O3 proxy do SP1)

Comando: `/usr/bin/time -v ./target/release/cartoengram analyze ~/apps/community/GitNexus --json`

| Métrica | Valor medido | Alvo (spec §9) | Veredito |
|---|---|---|---|
| Wall time (`time -v` Elapsed) | 1.12 s | < 10 s | PASS |
| Peak RSS (`time -v` Maximum resident set size) | 58 780 KB (≈ 60.19 MB) | < 524 288 000 B (500 MB) | PASS |
| `peak_rss_bytes` (self-reportado no JSON) | 60 190 720 B | — | consistente com `time -v` |
| files_failed | 0 | esperado 0 | PASS |
| files_with_syntax_errors | 41 | informativo | — |
| skipped_non_utf8 / skipped_too_large | 0 / 0 | — | — |
| loc_total | 502 002 | — | — |
| nós totais | 13 154 (Class 407, Enum 2, File 2371, Folder 699, Function 6546, Interface 933, Method 2103, Struct 84, Trait 9) | — | — |
| arestas totais | 22 253 (CALLS 9100, CONTAINS 3069, DEFINES 10084) | — | — |
| unresolved_calls | 37 769 | informativo | — |
| calls_without_enclosing | 136 226 | informativo | — |
| phase_ms | scan=477 parse=603 structure=2 build=13 | — | — |

**Veredito critério 1: PASS** (wall 1.12 s « 10 s; RSS ≈ 60 MB « 500 MB).

## Critério 2 — Determinismo

Comandos:
```
./target/release/cartoengram analyze ~/apps/community/GitNexus --out /tmp/ce-a
./target/release/cartoengram analyze ~/apps/community/GitNexus --out /tmp/ce-b --threads 2
diff -q /tmp/ce-a/nodes.jsonl /tmp/ce-b/nodes.jsonl
diff -q /tmp/ce-a/edges.jsonl /tmp/ce-b/edges.jsonl
```

- Run A (threads padrão): exit 0, 13 154 nós / 22 253 arestas, pico RSS relatado 59 MB.
- Run B (`--threads 2`): exit 0, mesmas contagens (13 154 nós / 22 253 arestas), pico RSS relatado 37 MB.
- `diff -q nodes.jsonl`: sem saída (arquivos idênticos), exit 0.
- `diff -q edges.jsonl`: sem saída (arquivos idênticos), exit 0.
- `wc -l`: ambos os pares com 13 154 / 22 253 linhas.

**Veredito critério 2: PASS** (JSONL byte-idêntico entre execução com threads padrão e `--threads 2`).

## Critério 3 — Stress (4 repos, zero crashes)

Comando por repo: `./target/release/cartoengram analyze "$repo" --json` sob `/usr/bin/time -v`, stderr inspecionado para "panic".

| Repo | Exit | Wall | Peak RSS | files_failed | syntax_errors | too_large | non_utf8 | nós | arestas | unresolved_calls | Panic? |
|---|---|---|---|---|---|---|---|---|---|---|---|
| zellij | 0 | 0.52 s | 108 496 KB (≈111.1 MB) | 0 | 1 | 0 | 0 | 10 425 | 28 026 | 75 524 | não |
| d3 | 0 | 0.06 s | 13 092 KB (≈13.3 MB) | 0 | 1 | 0 | 0 | 69 | 87 | 63 | não |
| echarts | 0 | 0.41 s | 50 136 KB (≈51.3 MB) | 0 | 0 | 1 | 0 | 6 214 | 10 834 | 18 097 | não |
| claude-code | 0 | 0.71 s | 48 824 KB (≈50.0 MB) | 0 | 4 | 0 | 0 | 13 803 | 24 749 | 61 702 | não |

Nenhum "FALHOU" impresso pelo loop de stress; nenhum panic observado em stderr nas 4 execuções.

Nota sobre d3: a contagem de nós/arestas (69/87) é pequena porque o checkout local do repositório em `~/apps/community/d3` contém pouco código-fonte de primeira ordem sob a raiz analisada (grande parte do conteúdo do projeto real está em subpacotes/dependências não presentes neste checkout). Isso não constitui falha: `files_failed=0`, exit 0, sem panics — o critério de stress é sobre robustez de execução, não sobre volume de código.

**Veredito critério 3: PASS** (4/4 exit 0, `files_failed=0` em todos, nenhum panic).

## Veredito final (spec §9)

| Critério | Veredito |
|---|---|
| GitNexus wall < 10 s | PASS (1.12 s) |
| GitNexus peak_rss_bytes < 500 MB | PASS (≈60.19 MB) |
| Determinismo (diff vazio, threads padrão vs 2) | PASS |
| Stress 4 repos (exit 0, sem panics) | PASS |
| files_failed == 0 em todas as execuções | PASS (0 em GitNexus e nos 4 repos de stress) |

**SP1 aceito: todos os critérios do §9 passaram com os números medidos acima.**
