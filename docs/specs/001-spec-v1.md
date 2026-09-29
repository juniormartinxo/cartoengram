# Spec 001 — cartoengram v1

**Status:** rascunho para revisão · **Data:** 2026-07-05 · **Fase seguinte:** planos de implementação (apenas após aprovação desta spec)

> **Revisão de escopo — 2026-09-25:** o [mapa de decisões](../adr/README.md) consolida Q1–Q16, concretizadas na [spec técnica #1](https://github.com/juniormartinxo/cartoengram/issues/1). A entrega inicial atende Claude Code e Codex via MCP e skills em Linux x86_64, com `setup`, `doctor` e `uninstall`, análise individual por repositório, criação e atualização automáticas do índice sob demanda, espera configurável de 5 s com continuidade e resultados parciais com limites explícitos. A análise entre repositórios fica para expansão futura prevista na arquitetura. A correção será qualificada pelo código e pelo uso real nos clientes. O restante deste documento preserva a base histórica onde não conflitante com os ADRs e a nova spec; o [plano da revisão](../plans/001-consultas-confiaveis/README.md) foi aprovado e publicado, e a implementação permanece pendente.

## 1. Visão e posicionamento

cartoengram é um **sucessor independente** do GitNexus, reescrito em Rust: um indexador de código que constrói um grafo de conhecimento (símbolos, chamadas, imports, heranças, comunidades, processos) consultável por agentes de IA via MCP, CLI e Cypher.

"Sucessor independente" significa: **não** é um substituto drop-in do GitNexus. O GitNexus serve como **comparador de validação** durante o porte, mas o schema, os formatos em disco e o produto podem divergir quando houver justificativa registrada. Conforme o [ADR 0004](../adr/0004-qualificar-pelo-codigo-e-pelo-uso-real.md), divergências serão julgadas por respostas esperadas verificadas no próprio código.

### Motivação (resumo da análise de 2026-07-05)

O GitNexus (TypeScript/Node, ~204k LOC core) atinge limites estruturais do V8: piso de heap de 16 GB, cap de 0,75×RAM com re-exec do processo, swap-thrash documentado, leak nativo do tree-sitter contornado com worker pool + store em disco, e 13% do histórico de commits dedicado a memória/OOM/crash. Em Rust, a representação do grafo cai de ~250–500 bytes/aresta (objetos V8 + índices Map/Set) para ~16 bytes/aresta (structs empacotadas + string interning) — ganho estimado de 5–10× em memória de pico, além da eliminação estrutural das classes de crash do runtime Node.

## 2. Objetivos e não-objetivos

### Objetivos da v1

| # | Objetivo | Métrica de aceitação (alvos; baseline a medir na fase de plano) |
|---|---|---|
| O1 | Indexação com memória modesta | Indexar o repo GitNexus (~450k LOC) com pico de RSS **< 2 GB**, sem embeddings |
| O2 | Estabilidade | Zero crashes numa suíte de stress (indexar em loop: zellij, d3, echarts, claude-code, GitNexus) |
| O3 | Velocidade | `analyze` completo do repo GitNexus **≤ 50%** do wall time do GitNexus na mesma máquina |
| O4 | Consultável por agentes | Tools MCP núcleo funcionais: `query`, `context`, `impact`, `cypher`, `trace`, `list_repos`, `detect_changes` |
| O5 | Correção verificada no código | Corpus versionado nas cinco linguagens; medir relações perdidas e indevidas; GitNexus como comparador, conforme ADR 0004 |
| O6 | Distribuição simples | Executável via `cargo build --release` para Linux x86_64; instalação e dependências nativas validadas; núcleo sem runtime Node nem postinstall |

### Não-objetivos da v1 (adiados, não descartados)

- PDG/taint (`--pdg`, CFG, REACHING_DEF, CDG, explain, pdg_query)
- Grupos cross-repo (`@group`, Contract Registry, cross-impact/trace)
- Geração de wiki e arquivos de contexto de IA (AGENTS.md/CLAUDE.md)
- Web UI (decisão sobre reuso vs nova fica para v2)
- 16 linguagens (v1 fecha em 5 — ver §5)
- COBOL, Vue events, DI/INJECTS, ORM/QUERIES, rename assistido

## 3. Decisões fixadas

| Decisão | Valor | Racional |
|---|---|---|
| Linguagem | Rust (edition 2024, MSRV 1.85) | Análise 2026-07-05: memória + estabilidade são estruturais do Node |
| Storage | **LadybugDB permanente**, via crate oficial `lbug` (versão pinada) | Decisão do usuário 2026-07-05: Cypher + FTS + vetor prontos; evita construir engine |
| Abstração de storage | Trait `GraphStore` desde o dia 1 | Hedge de governança (fork jovem) e testabilidade; custo ~zero |
| Posicionamento | Sucessor independente | Decisão do usuário 2026-07-05 |
| Concorrência de escrita | **Rebuild em diretório temporário + atomic rename**; single-writer por design | Elimina a classe de deadlock multi-writer; não portar sondagem de locks |
| Parsing | tree-sitter (bindings Rust canônicos) + rayon em memória compartilhada | Sem worker pool, sem serialização, sem store intermediário em disco |
| Grafo em memória | Arenas + string interning + ids `u32`; aresta ≤ 16 B, nó ≤ 32 B (asserts de `size_of` no CI) | O núcleo do ganho de memória |
| Schema do banco | Baseline = schema GitNexus (tabelas de nó por label + `CodeRelation` única) | Viabiliza o oráculo; divergências pós-validação registradas em `docs/schema-changes.md` |
| MCP | SDK oficial Rust (`rmcp`); nomes das tools núcleo mantidos | Skills/hábitos de agentes existentes continuam funcionando |
| Embeddings | arctic-embed-xs 384D via `fastembed`/`ort`; incremental por hash de conteúdo | Mesmo modelo do GitNexus; ONNX Runtime idêntico por baixo |
| Busca | FTS (BM25) + VECTOR do LadybugDB, fusão RRF (K=60) em Rust | Paridade com a busca híbrida atual |
| Identidade em disco | `.cartoengram/` no repo indexado; `~/.cartoengram/registry.json` global | Sucessor independente — sem colisão com `.gitnexus/` |
| Telemetria | Nenhuma | GitNexus embute scarf; a remoção é uma melhoria deliberada |

## 4. Arquitetura de alto nível

Workspace Cargo com 6 crates:

```
crates/
  graph/    # modelo compacto: Interner, NodeId/StrId u32, Node/Edge packed, índices por tipo
  ingest/   # scan (ignore/gitignore) → parse (tree-sitter+rayon) → imports → scope-resolution
            #   → prune → mro → communities (Leiden) → processes  [DAG de fases tipado]
  store/    # trait GraphStore + backend lbug (bulk load via COPY, FTS/VECTOR indexes,
            #   atomic swap do diretório do índice)
  search/   # BM25 + vetor + RRF; ranking
  mcp/      # servidor MCP (rmcp, stdio) + registry de repos
  cli/      # bin `cartoengram`: analyze, query, context, impact, cypher, serve? (v1: sem HTTP)
```

Princípios herdados da análise:

1. **Uma passada, memória proporcional e pequena**: fases mutam um único `KnowledgeGraph` compacto (como no GitNexus, mas com constante ~10× menor); avaliar na fase de plano se `communities`/`processes` podem ler do store em vez da memória.
2. **Paralelismo sem fronteira de serialização**: `Tree` do tree-sitter é `Send`; rayon com parser por thread; merge single-writer no fim.
3. **O que deliberadamente NÃO portamos** (obsoleto por construção em Rust): re-exec com `--max-old-space-size`, heurísticas de detecção de OOM por frase de stderr, worker pool obrigatório + `ParsedFile` store em disco, sondagem de locks via `lsof`, ajustes de `--stack-size`.

## 5. Linguagens da v1

Censo do ecossistema do usuário (2026-07-05, `~/apps`): Python 54k arquivos, TS/TSX 9,5k, JS 2,2k, Rust crescente (este projeto, zellij).

**v1:** Python, TypeScript, TSX, JavaScript, Rust — cobre o uso real + self-hosting (cartoengram indexa a si mesmo e ao GitNexus).

Extensibilidade: trait `LanguageProvider` (porta do conceito do GitNexus: queries tree-sitter com capture tags unificadas `@definition.*`, `@call.name`, `@import.source`; semântica de import `named`/`namespace`/`wildcard`; estratégia de MRO `first-wins`/`c3`). Adicionar linguagem = 1 impl + 1 registro.

## 6. Milestones

| M | Entrega | Critério de saída |
|---|---|---|
| M0 | Workspace + `graph` compacto + scan/parse das 5 linguagens + CLI `analyze` com stats (nós/arestas/RSS/tempos) | Indexa GitNexus e a si mesmo sem crash; asserts de layout no CI |
| M1 | `store`: schema LadybugDB + bulk load + atomic swap + `cartoengram.json` + registry | `.cartoengram/` consultável via Cypher manualmente; O1 medido |
| M2 | Resolução: imports (3 tiers de confiança), scope-resolution, heranças + MRO, CALLS cross-file | O5 qualificado por respostas verificadas no código; comparações com GitNexus documentadas |
| M3 | MCP server com tools núcleo (O4) + staleness (lastCommit vs HEAD), no marco original | A revisão exige também mudanças sem commit e uso real em Claude Code e Codex; ver ADRs 0003 e 0004 |
| M4 | Busca híbrida: FTS + embeddings incrementais + RRF | Paridade qualitativa de ranking com GitNexus em queries de teste |
| M5 | Communities (Leiden) + processes + routes/tools básicos | O2 (stress) e O3 (velocidade) medidos e reportados |

## 7. Riscos e mitigações

| Risco | Mitigação |
|---|---|
| `lbug`/LadybugDB é fork jovem (2025) do Kùzu arquivado | Pin exato de versão; trait `GraphStore` isola; smoke test do backend no CI |
| Crashes do core C++ do LadybugDB (histórico: deadlock multi-writer, double-free) | Single-writer por design + atomic swap; RAII elimina a classe de bugs de ordem de destruição que afetava o binding Node |
| Leiden sem crate maduro em Rust | Porta manual (algoritmo contido, centenas de linhas); validar modularidade vs saída do GitNexus |
| Build C++ do lbug lento no CI | Cache de target/; job separado para o backend |
| Explosão de escopo (16 linguagens, PDG, groups) | §2 não-objetivos é contrato; adições exigem nova spec |
| Divergência silenciosa vs oráculo | Fixtures versionadas + relatório de contagens por label/tipo em todo PR de M2+ |

## 8. Questões abertas para a fase de plano

1. **Teto de embeddings** — GitNexus desliga acima de 50k nós. Recomendação: subir o teto (avaliar 200k) já que 384D × 200k ≈ 300 MB e busca exata ainda é viável; medir.
2. **`serve` HTTP na v1?** — Recomendação: não (MCP stdio + CLI bastam); HTTP entra com a decisão de UI na v2.
3. **Formato do `impact`/`context` de saída** — manter JSON compatível com GitNexus ou redesenhar? Recomendação: redesenhar com parcimônia (sucessor independente), documentando o contrato.
4. **Política de atualização do lbug** — Recomendação: pin exato + upgrade manual com changelog lido; sem ranges `^`.
5. **Nome do binário** — Recomendação: `cartoengram` (alias fica a cargo do usuário).

## 9. Referências

- Análise de viabilidade e de storage: conversa de 2026-07-05 (memória do projeto).
- GitNexus: `~/apps/community/GitNexus` — `ARCHITECTURE.md` (pipeline de 15 fases, schema, chunked parse), `analyze.ts` (gestão de heap), issue #2038 (leak nativo do tree-sitter).
- LadybugDB: https://github.com/LadybugDB/ladybug · crate `lbug`: https://crates.io/crates/lbug
