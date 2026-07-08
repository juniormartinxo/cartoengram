# cartoengram-bench

Data: 2026-07-07 · host: Jarvis

## GitNexus (3612 arquivos-fonte)

| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |
|---|---|---|---|---|---|---|---|
| cartoengram | 3.0 | 398.5 | 50.8 | 502002 | 13154 | 22253 | ok |
| gitnexus | 59.9 | 4243.0 | 355.3 | - | 19047 | 51467 | ok |

**ganho:         19.7x mais rápido, 10.6x menos RSS**

## zellij (320 arquivos-fonte)

| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |
|---|---|---|---|---|---|---|---|
| cartoengram | 3.7 | 437.9 | 224.7 | - | - | - | crash |
| gitnexus | 72.0 | 2917.3 | 265.4 | - | 16882 | 62720 | ok |

## d3 (28 arquivos-fonte)

| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |
|---|---|---|---|---|---|---|---|
| cartoengram | 0.9 | 206.2 | 4.0 | 555 | 69 | 87 | ok |
| gitnexus | 6.3 | 757.5 | 28.4 | - | 1779 | 2367 | ok |

**ganho:         7.2x mais rápido, 3.7x menos RSS**

## echarts (819 arquivos-fonte)

| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |
|---|---|---|---|---|---|---|---|
| cartoengram | 1.9 | 334.5 | 33.4 | 204787 | 6214 | 10834 | ok |
| gitnexus | 26.9 | 2022.3 | 182.4 | - | 12109 | 32073 | ok |

**ganho:         13.8x mais rápido, 6.0x menos RSS**

## claude-code (1902 arquivos-fonte)

| ferramenta | wall(s) | RSS-pico(MB) | índice(MB) | loc | nós | arestas | status |
|---|---|---|---|---|---|---|---|
| cartoengram | 3.1 | 386.0 | 60.3 | 513237 | 13803 | 24749 | ok |
| gitnexus | 44.4 | 2696.4 | 362.7 | - | 23599 | 73620 | ok |

**ganho:         14.1x mais rápido, 7.0x menos RSS**

> RESSALVA METODOLÓGICA: mesmo sem --embeddings, o GitNexus roda por padrão MRO, resolução de imports/heranças, CALLS cross-file, communities (Leiden) e processes. O cartoengram no estágio atual (SP1+SP2) ainda não faz nenhuma dessas coisas — isso é esperado e declarado, não um bug. A comparação é hoje-vs-hoje: o gap de ESCOPO encolhe a cada SP futuro do cartoengram, mas isso não deve ser confundido com o gap de MEMÓRIA/TEMPO, que é estrutural (Rust vs Node) e não desaparece conforme o escopo se equipara.
