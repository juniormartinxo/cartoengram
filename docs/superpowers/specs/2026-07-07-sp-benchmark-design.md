# SP-Bench — Benchmark cartoengram vs GitNexus: Design

**Status:** brainstorming concluído (superpowers) · aguardando revisão · **Data:** 2026-07-07
**Contexto macro:** [docs/specs/001-spec-v1.md](../../specs/001-spec-v1.md) · **Estado:** SP1+SP2 completos e mergeados
**Natureza:** não é um SP do roadmap (SP1–SP6); é uma ferramenta transversal de medição que acompanhará o projeto por todos os SPs.

## 1. Objetivo

Uma ferramenta reproduzível que responde, com números medidos na máquina do usuário, à pergunta que originou o projeto: **"trocar Node por Rust dá ganho significativo de memória/tempo?"** — e que continua respondendo isso a cada SP futuro, mostrando o gap encolhendo em escopo à medida que cartoengram alcança o GitNexus em funcionalidade.

Dois eixos, ambos pedidos pelo usuário:
1. **Ponta a ponta**: `cartoengram analyze` real em repos reais (tempo, pico de RSS, tamanho do índice).
2. **Comparação direta**: mesma medição para `gitnexus analyze` no mesmo repo, lado a lado.

## 2. Decisões de brainstorming (2026-07-07)

| Questão | Decisão |
|---|---|
| Foco | **Ambos**: ponta a ponta (item 1) **e** comparação direta cartoengram vs GitNexus (item 3) |
| Corpus | Os **5 repos de stress do SP1**: GitNexus, zellij, d3, echarts, claude-code (`~/apps/community/`) |
| Lado GitNexus | **Rodar de verdade** a cada execução (`gitnexus analyze --force`, sem `--embeddings`/`--skills`) |
| Implementação | **Novo crate `crates/bench`**, binário `cartoengram-bench`, que faz spawn dos dois como subprocessos, mede tempo/RSS e formata a saída |
| Metodologia (escopo desigual) | Rodar GitNexus **cheio** (`--force`) + **nota honesta** no relatório: GitNexus faz MRO/DI/communities/processes; cartoengram (SP1+SP2) ainda não. Comparação é **hoje-vs-hoje**; o gap encolhe a cada SP |

## 3. A ressalva metodológica (registrada explicitamente)

O relatório **sempre** carrega este aviso, porque a comparação é honesta só se o leitor souber o que está e o que não está sendo comparado:

- `gitnexus analyze` sem `--force` faz **early-exit se o commit não mudou** → por isso `--force` sempre, para medir trabalho real e não um no-op.
- Mesmo sem `--embeddings`, o GitNexus por padrão roda **MRO, resolução de DI, communities (Leiden) e processes**. O cartoengram no estágio atual (SP1+SP2) **não faz nenhuma dessas quatro coisas** (chegam em SP3/SP6).
- Portanto, cartoengram fazendo "menos trabalho" é **esperado e declarado**. O benchmark mede o **hoje**: a cada SP futuro, o cartoengram faz mais, e o mesmo comando de benchmark mostra o gap de escopo encolhendo sem o gap de memória/tempo voltar.
- `--embeddings`/`--skills` ficam **fora** dos dois lados (embeddings são SP5; incluí-los mediria download de modelo + inferência, não indexação).

## 4. Arquitetura

```
crates/bench/  cartoengram-bench   (binário, não faz parte do índice/produto)
  src/main.rs        CLI: cartoengram-bench [--repos <lista>] [--only cartoengram|gitnexus]
                          [--runs N] [--json] [--out <arquivo.md>]
  src/corpus.rs      Os 5 repos-alvo (path + nome), com resolução/validação de existência
  src/runner.rs      spawn de 1 subprocesso, mede wall-time + pico RSS + exit status
  src/measure.rs     coleta de RSS (ver §6) e tamanho de diretório de índice
  src/report.rs      formatação: tabela texto (default), --json, --out markdown
```

- **Sem alteração** em nenhum crate existente (graph/ingest/cli/store). O bench é um observador externo: chama os binários já instalados como caixa-preta.
- Reaproveita `serde`/`serde_json` (já no workspace) para o modo `--json`. Nenhuma dependência nova pesada; possivelmente só o que já temos.
- Fica no workspace mas **fora do caminho de produção** — `cargo build --release` continua produzindo `cartoengram`; `cartoengram-bench` é um alvo separado, opt-in.

## 5. O que é medido, por execução (repo × ferramenta)

| Métrica | Como |
|---|---|
| **Wall-time total** | `Instant` em volta do spawn→wait do subprocesso |
| **Pico de RSS** | ver §6 (a métrica que importa — é a origem do projeto) |
| **Tamanho do índice** | `du` do `.cartoengram/` (nosso) e do índice equivalente do GitNexus |
| **Exit status** | sucesso/OOM/crash — GitNexus crasha; capturar isso **é um resultado**, não um erro do bench |
| **LOC / nós / arestas** | parseados do stdout de cada ferramenta (ambas já reportam), para contextualizar o custo |

## 6. Medição de RSS (a decisão técnica central)

O `analyze` do cartoengram já auto-reporta pico de RSS via `/proc/self/status:VmHWM`, mas o bench precisa medir **um subprocesso que ele não controla** (vale para os dois lados, simetria). Opções:

- **A — `/usr/bin/time -v`** (mede `Maximum resident set size`): simples, robusto, é exatamente o que o usuário decidiu usar para o GitNexus no brainstorming. **Escolhida.** O bench faz spawn de `/usr/bin/time -v <cmd>` e parseia a linha `Maximum resident set size (kbytes)` do stderr. Simetria total: mesma régua para os dois binários.
- B — amostragem de `/proc/<pid>/status` em thread paralela: mais preciso em teoria, mas amostra pode perder o pico; mais código; descartada.
- C — cgroups: robusto mas exige setup/privilégio; descartada.

Risco de A: exige `/usr/bin/time` (o binário GNU, não o builtin do shell) presente. O bench **detecta na inicialização** e, se ausente, dá erro acionável (`apt install time`) em vez de medição silenciosamente errada.

## 7. Fluxo de uma corrida

```
1. pré-checagem: /usr/bin/time existe? os dois binários existem? os repos existem?  (senão, erro acionável)
2. para cada repo do corpus:
   a. para cada ferramenta (cartoengram, gitnexus):
      - warm-up opcional (descarta a 1ª corrida se --runs>1, p/ tirar cold cache de disco)
      - spawn `/usr/bin/time -v <ferramenta> analyze <repo-path> [flags]`
      - captura wall, RSS-pico, exit, stdout (p/ LOC/nós/arestas), tamanho do índice
   b. registra a linha do repo
3. emite relatório: tabela lado-a-lado + a ressalva §3 sempre no rodapé
```

- **Isolamento**: cada ferramenta grava no seu próprio local de índice; o bench não os mistura. Para o GitNexus, o `.gitnexus`/índice do repo; para nós, `.cartoengram/`. O bench **não** apaga índices do usuário sem avisar (mesma postura anti-`rm` do resto do projeto).
- **Flags fixas**: cartoengram → `analyze <path>` (persiste por default); gitnexus → `analyze <path> --force` (sem embeddings/skills).

## 8. Formato de saída

**Texto (default)** — uma tabela por repo + resumo:

```
== cartoengram-bench ==  (2026-07-07, host: <uname>)

repo: GitNexus (2346 arquivos-fonte)
  ferramenta     wall(s)   RSS-pico(MB)   índice(MB)   nós      arestas   status
  cartoengram      3.4          431          <n>       <n>       <n>      ok
  gitnexus        <n>          <n>          <n>        <n>       <n>      <ok|OOM|crash>
  ganho:         Xx mais rápido, Yx menos RSS

... (demais repos) ...

RESSALVA: GitNexus roda MRO/DI/communities/processes; cartoengram (SP1+SP2) ainda não.
Comparação hoje-vs-hoje; ver §3 do design.
```

**`--json`**: mesma informação estruturada (para CI/gráficos futuros).
**`--out <arquivo.md>`**: markdown persistível em `docs/` para registrar corridas datadas.

## 9. Testes e critérios de aceitação

- **Unit**: parse da linha `Maximum resident set size` do `time -v` (com fixtures de stderr real); parse de LOC/nós/arestas do stdout de cada ferramenta; `du` de diretório; formatação da tabela (larguras, caso de crash).
- **Integração leve**: rodar o runner contra um comando de brinquedo (`/usr/bin/time -v /bin/echo`) e validar que wall/RSS/exit são capturados — sem depender de rodar as ferramentas reais no teste (que são lentas).
- **Aceitação** (na máquina do usuário, doc de resultados datado): `cartoengram-bench` roda o corpus dos 5 repos, produz a tabela comparativa, e o markdown de resultados é commitado em `docs/superpowers/specs/`. Sucesso = números reais dos dois lados (ou crash do GitNexus capturado como status), com a ressalva §3 presente.

## 10. Riscos

| Risco | Mitigação |
|---|---|
| `/usr/bin/time` GNU ausente | Detecção na inicialização + erro acionável (não medir errado em silêncio) |
| GitNexus crasha/OOM num repo | É **um resultado**, não uma falha do bench: status `crash`/`OOM` na tabela, corrida continua |
| Índices poluindo repos do usuário | Só grava nos locais-padrão de cada ferramenta; nunca apaga sem avisar; documenta onde escreve |
| Variância de wall-time (cache de disco, carga) | `--runs N` com descarte de warm-up; relatório nota que wall é indicativo, RSS é o número duro |
| d3 tem só ~15 arquivos-fonte (meta-pacote) | Mantido como no SP1; a tabela mostra o tamanho, o leitor calibra; corpus reflete a decisão do brainstorming |
| Escopo desigual mal-interpretado | Ressalva §3 **sempre** no rodapé de todo relatório (texto, json, markdown) |
```

