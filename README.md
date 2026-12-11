# Cartoengram

**Indexador de código em Rust que transforma um repositório num grafo consultável por agentes de IA.**

O Cartoengram lê o código com tree-sitter, resolve imports, chamadas e heranças entre arquivos e grava o resultado num banco de grafos embutido. Um agente como o Claude Code ou o Codex consulta esse grafo por MCP para responder perguntas que a busca por texto não resolve: quem chama esta função, o que quebra se eu mudar este tipo, por onde uma requisição passa até chegar aqui.

É um binário único, sem serviço rodando e sem telemetria. O índice fica em `.cartoengram/`, dentro do próprio repositório analisado.

| | |
|---|---|
| Estado | Em desenvolvimento (0.1.0). Funciona de ponta a ponta; a qualificação de correção está em andamento |
| Linguagens analisadas | Python, TypeScript, TSX, JavaScript e Rust |
| Plataforma | Linux x86_64 |
| Código | 8 crates, cerca de 33 mil linhas de Rust e 494 testes |

## O que ele faz

```console
$ cartoengram analyze .
arquivos por linguagem:
  javascript   17
  python       36
  rust         139
  tsx          14
  typescript   33
loc total: 40135
nós por label:
  Function       1192
  Method         254
  Struct         194
  ...
arestas por tipo:
  CALLS          2239
  DEFINES        2650
  IMPORTS        87
  ...
tempo (ms): scan=6 structure=0 parse=635 build=38 persist=5804
grafo (bytes): nodes=114688 edges=131072 interner=363520 índices=75656 total=684936
pico RSS: 279 MB
insight: communities=202 processes=279 entry_points=200 modularity=0.8276 insight_ms=29
surface: routes=0 tools=9 fetch_edges=0 surface_ms=0
```

Essa saída, abreviada, é do Cartoengram analisando o próprio repositório: 239 arquivos em 6,7 segundos, com cerca de 280 MB de pico de memória. O grafo inteiro ocupa menos de 700 KB em memória; quase todo o tempo é a gravação no banco.

Com o índice pronto, as consultas saem pela linha de comando ou pelo servidor MCP, com o mesmo payload nos dois:

| Comando | Pergunta que responde |
|---|---|
| `query "texto"` | Onde está o código que trata disto? Busca BM25, combinada com busca semântica quando o índice tem embeddings |
| `context SÍMBOLO` | Quem chama, quem é chamado, a que classe pertence e de quais fluxos participa |
| `impact SÍMBOLO` | O que depende disto, nível por nível, e quais fluxos são atingidos |
| `trace ORIGEM DESTINO` | Qual é o menor caminho de chamadas entre dois símbolos |
| `detect-changes` | Quais símbolos as alterações ainda não commitadas tocam, e quem os chama |
| `cypher "MATCH ..."` | Qualquer pergunta sobre o grafo, em Cypher, com conexão somente leitura |

Um exemplo, ainda no próprio repositório:

```console
$ cartoengram impact resolve_import_path --max-depth 2 | jq '{risk, summary}'
{
  "risk": "HIGH",
  "summary": { "directCount": 28, "maxDepthReached": 2, "totalCount": 32 }
}

$ cartoengram cypher "MATCH (t:Tool) RETURN t.name ORDER BY t.name" | jq -r .markdown
| t.name |
|---|
| context |
| cypher |
| detect_changes |
| impact |
| list_repos |
| query |
| route_map |
| tool_map |
| trace |
```

A segunda consulta mostra o indexador reconhecendo as nove ferramentas MCP declaradas no seu próprio código.

Além de símbolos e chamadas, o `analyze` também:

- agrupa o código em **comunidades** (algoritmo de Leiden) e detecta **processos**, que são os fluxos de execução a partir dos pontos de entrada;
- mapeia a **superfície de API**: rotas HTTP (Next.js, Expo, FastAPI, Django e decorators), ferramentas MCP e as chamadas `fetch` que consomem cada rota;
- gera **embeddings** opcionais (`--embeddings`, modelo arctic-embed-xs de 384 dimensões, executado localmente), reaproveitando os vetores de trechos que não mudaram.

## Como funciona

```mermaid
flowchart LR
    A[scan<br/>respeita .gitignore] --> B[parse<br/>tree-sitter em paralelo]
    B --> C[resolução<br/>imports, escopos,<br/>heranças, chamadas]
    C --> D[grafo em memória<br/>ids u32 e strings internadas]
    D --> E[comunidades,<br/>processos e superfície]
    E --> F[(LadybugDB<br/>.cartoengram/)]
    F --> G[CLI]
    F --> H[servidor MCP]
```

| Crate | Responsabilidade | Linhas |
|---|---|---:|
| [`graph`](crates/graph) | Grafo em memória: arenas, interning de strings, nó de 28 bytes e aresta de 16 bytes | 721 |
| [`ingest`](crates/ingest) | Varredura, parse com tree-sitter, resolução de imports, escopos, heranças, MRO e chamadas; detecção de rotas e ferramentas | 18.160 |
| [`store`](crates/store) | Persistência no LadybugDB atrás da trait `GraphStore`: carga em massa por CSV, troca atômica do índice e registro de repositórios | 2.203 |
| [`search`](crates/search) | BM25 próprio, embeddings, similaridade por cosseno e fusão por RRF | 1.073 |
| [`insight`](crates/insight) | Comunidades (Leiden) e processos | 2.444 |
| [`mcp`](crates/mcp) | Servidor MCP por stdio: 9 ferramentas, recursos `cartoengram://` e prompts | 3.655 |
| [`cli`](crates/cli) | Binário `cartoengram` | 1.029 |
| [`bench`](crates/bench) | Benchmark comparativo e executor do corpus de qualificação | 3.884 |

## Decisões de engenharia

**O grafo cabe em pouco espaço porque foi desenhado para isso.** Nós e arestas são structs planas em vetores, ligadas por ids `u32`, e todo texto passa por um interner. Uma aresta ocupa 16 bytes. É daqui que vem a diferença de memória em relação a implementações que guardam o grafo como objetos e mapas.

**Indexar nunca deixa o repositório sem índice.** O `analyze` monta o banco novo num diretório temporário e só então troca pelo anterior. O servidor MCP confere o dispositivo e o inode do arquivo a cada consulta e reabre a conexão quando percebe a troca, então dá para reindexar com o agente em uso.

**A correção é medida contra o código, não contra outra ferramenta.** O [corpus de qualificação](corpus/README.md) tem 39 casos pequenos nas cinco linguagens, 25 relações anotadas em código real e 20 consultas de busca. A resposta esperada de cada caso vem da leitura do código, com justificativa em `arquivo:linha`. Uma catraca no `make gate` falha se aparecer uma divergência nova e também se uma divergência conhecida sumir sem o registro ser atualizado.

**CLI e MCP devolvem exatamente a mesma coisa.** Um teste sobe o servidor MCP real, faz as mesmas cinco consultas pelos dois caminhos e compara as respostas byte a byte. Foi esse teste que revelou uma ordenação não determinística no `context`, corrigida na origem.

**O Leiden foi portado com um juiz.** A implementação em Rust é comparada, nó a nó e com a mesma semente, com a implementação de referência em JavaScript (graphology-communities-leiden). `make equivalence` falha se a referência não estiver disponível, em vez de pular o teste em silêncio.

**Limites do banco viram guardas com teste.** Um arquivo JavaScript minificado de 290 KB numa única linha derrubava a carga do banco. A correção teve duas partes: arquivos com linhas acima de 5.000 bytes entram no grafo sem extração de símbolos, e o buffer do banco é dimensionado pelo maior CSV da carga. Os valores calibrados têm um teste que impede a alteração sem revisão.

## Estado atual e limites

O Cartoengram ainda perde relações que existem no código. A linha de base do corpus, nos 39 casos sintéticos:

| Linguagem | Relações esperadas | Exatas | Ausentes | Indevidas |
|---|---:|---:|---:|---:|
| JavaScript | 15 | 8 | 6 | 3 |
| Python | 24 | 19 | 5 | 1 |
| Rust | 19 | 10 | 9 | 0 |
| TSX | 14 | 13 | 1 | 0 |
| TypeScript | 23 | 19 | 4 | 3 |
| **Total** | **95** | **69** | **25** | **7** |

"Exata" é a relação com tipo, origem e destino idênticos ao esperado; "indevida" é uma relação apontada que não existe no código. As 59 divergências conhecidas estão listadas em [`corpus/baseline/known-failures.toml`](corpus/baseline/known-failures.toml), e o [relatório completo](corpus/baseline/report.md) detalha cada construção. As lacunas mais relevantes hoje:

- chamadas em que o tipo do receptor vem de uma atribuição ou de uma anotação de tipo (`x = Foo(); x.bar()`);
- chamadas Rust por caminho totalmente qualificado e parte dos `use` entre módulos;
- herança em JavaScript puro;
- busca só lexical com 4 acertos em 10 nas consultas conceituais.

Também ainda não existem: atualização automática do índice quando o código muda, aviso explícito de que um resultado é parcial, os comandos `setup`, `doctor` e `uninstall` para instalar a integração nos agentes, e a análise entre repositórios. Tudo isso está decidido nos [ADRs](docs/adr/README.md) e dividido em 19 tarefas no [plano de consultas confiáveis](docs/plans/001-consultas-confiaveis/README.md).

### Desempenho

Medição de julho de 2026, com `analyze` sem embeddings, numa única máquina:

| Repositório | Tempo | Pico de memória |
|---|---:|---:|
| GitNexus (~502 mil linhas) | 4,30 s | 384 MB |
| claude-code (~384 mil linhas) | 3,82 s | 453 MB |
| zellij (~270 mil linhas, Rust) | 3,51 s | 407 MB |
| echarts (~202 mil linhas) | 2,72 s | 364 MB |
| d3 | 1,17 s | 224 MB |

Nessa mesma rodada, o `cartoengram-bench` mediu o Cartoengram de 5 a 12 vezes mais rápido que o GitNexus e com cerca de 4 vezes menos memória. Trate esses números como históricos: o código mudou desde então, as duas ferramentas não analisam exatamente o mesmo conjunto de arquivos, e uma nova medição com escopo comparável é uma das tarefas do plano.

## Como rodar

Requisitos: Linux x86_64, [rustup](https://rustup.rs) (a versão do Rust vem de `rust-toolchain.toml`) e os cabeçalhos do OpenSSL (`libssl-dev` no Debian e no Ubuntu).

```sh
git clone https://github.com/juniormartinxo/cartoengram.git
cd cartoengram
make install                 # instala o binário em ~/.cargo/bin

cd /caminho/do/seu/projeto
cartoengram analyze          # cria o índice em .cartoengram/
cartoengram query "autenticação de usuário"
cartoengram context validateUser
cartoengram impact validateUser --direction upstream
```

Para usar num agente, registre o servidor MCP. No Claude Code, um `.mcp.json` na raiz do projeto:

```json
{
  "mcpServers": {
    "cartoengram": { "command": "cartoengram", "args": ["mcp"] }
  }
}
```

## Desenvolvimento

```sh
make lint      # rustfmt e clippy, sem nenhum aviso
make test      # suíte do workspace
make corpus    # catraca do corpus de qualificação (casos sintéticos)
make gate      # lint + test + equivalência do Leiden + corpus
```

`make equivalence` e `make corpus-full` comparam com um checkout local do GitNexus e precisam de Node.js; os demais alvos são autocontidos.

## Documentação

- [`CONTEXT.md`](CONTEXT.md): glossário do domínio (índice, versão analisada, defasagem, resultado parcial).
- [`docs/adr/`](docs/adr/README.md): as quatro decisões de arquitetura e o mapa de como se chegou a elas.
- [`docs/specs/001-spec-v1.md`](docs/specs/001-spec-v1.md): especificação original, com objetivos e métricas de aceite.
- [`docs/plans/001-consultas-confiaveis/`](docs/plans/001-consultas-confiaveis/README.md): o plano em andamento, tarefa por tarefa.
- [`corpus/`](corpus/README.md): casos, regras de julgamento e linha de base.

As tarefas são acompanhadas num tracker local. Por isso os links `localhost:43101` que aparecem nos ADRs e no plano não abrem fora da minha máquina; o conteúdo de cada tarefa está versionado em `docs/plans/`.

## Relação com o GitNexus

O Cartoengram nasceu do estudo do [GitNexus](https://github.com/abhigyanpatwari/GitNexus), um indexador de código em TypeScript: o modelo de grafo, os nomes das ferramentas MCP e vários algoritmos de resolução partem dele. A motivação da reescrita foi o consumo de memória e a estabilidade em repositórios grandes.

Ele não é um substituto transparente. O formato do índice e as respostas das ferramentas são próprios, e o GitNexus entra na qualificação como comparador, não como gabarito: quando as duas ferramentas divergem, vale o que o código analisado mostra.

## Autor

Junior Martins · [juniormartins.dev](https://www.juniormartins.dev) · [@juniormartinxo](https://github.com/juniormartinxo)
