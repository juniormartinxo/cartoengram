# Corpus de qualificação

Régua de correção do Cartoengram ([ADR 0004](../docs/adr/0004-qualificar-pelo-codigo-e-pelo-uso-real.md), tarefa [#2](https://github.com/juniormartinxo/cartoengram/issues/2)). Mede o que o índice encontra, perde ou inventa nas cinco linguagens (Python, TypeScript, TSX, JavaScript e Rust) e a relevância da busca.

As respostas esperadas vêm da leitura do código de cada caso. Elas não vêm da saída do Cartoengram nem da do GitNexus. O GitNexus aparece no relatório apenas como comparador.

## Conteúdo

| Caminho | O que é |
|---|---|
| `constructs.toml` | Construções declaradas e o suporte do Cartoengram por linguagem (`supported`, `limited`, `unsupported`), com evidência em `crates/ingest/src`. |
| `cases/<id>/src/` | Fixture sintética; é a raiz analisada. |
| `cases/<id>/expected.toml` | Linguagem, construção, tipo do caso, relações julgadas, relações esperadas, armadilhas e limitação esperada. Cada item traz a justificativa com `arquivo:linha`. |
| `real/samples.toml` | Locais de referência em código real (GitNexus e o próprio Cartoengram) com commits fixados. |
| `search/*.toml` | Consultas de busca com os conjuntos relevantes anotados. |
| `baseline/` | Linha de base: `report.md`, `report.json` e `known-failures.toml`. |

## Como executar

```sh
make corpus        # catraca dos casos sintéticos (autocontida; entra no `gate`)
make corpus-full   # catraca do corpus inteiro: amostras reais e busca (exige os checkouts)
cargo build --release -p cartoengram-cli -p cartoengram-bench
target/release/cartoengram-bench corpus \
  --cartoengram-bin target/release/cartoengram   # linha de base completa, com GitNexus se disponível
target/release/cartoengram-bench corpus --validate-only   # só a estrutura
```

- `--scope synthetic` roda só os casos sintéticos. Ele não depende de nenhum checkout, e a catraca compara apenas as divergências `case/…`.
- `--scope all` (padrão) inclui as amostras reais e a busca. Esse escopo indexa o GitNexus em escala real e por isso fica fora do `gate`, como o `equivalence-real`.

Entradas:
- Nada aborta o relatório. Uma falha de `analyze`, um commit fixado que não pode ser extraído ou uma consulta que falha viram divergência, e o que dependia deles é marcado como não executado.
- O executor usa o binário `cartoengram` informado. Cada caso é analisado numa cópia temporária, com `CARTOENGRAM_HOME` isolado, e lido pelo `cypher` do índice persistido (LadybugDB).
- Os repositórios reais são extraídos por `git archive` no commit fixado, a partir de `CARTOENGRAM_GITNEXUS_ROOT` (default `~/apps/community/GitNexus`) e `CARTOENGRAM_SELF_ROOT` (default: este repositório).
- O comparador roda `gitnexus analyze --force --skip-git --index-only` com `GITNEXUS_HOME` temporário, então não toca no registro do usuário. Sem `gitnexus` no PATH, a coluna dele sai como "ausente", nunca como aprovada. `--no-gitnexus` desliga o comparador.

`make test` roda o teste de estrutura (`crates/bench/tests/corpus_structure.rs`), que valida o corpus sem executar o indexador.

## Regras de julgamento

### Identidade dos nós

- Um nó é identificado por `Label:caminho:nome@linha` (linha 1-based da declaração). Um arquivo é identificado por `File:caminho`, com caminhos relativos à raiz analisada.
- Um componente ou função definido como `const X = () => …` é identificado pela linha da declaração, com label `Function`.

### Tipos de relação

- **CALLS**
  - O chamador é o menor símbolo nomeado que contém a chamada. Callbacks anônimos pertencem ao símbolo que os contém.
  - O uso JSX `<Comp />` é CALLS do componente que renderiza para o componente usado. Vários usos do mesmo par contam como uma relação.
  - Tags intrínsecas minúsculas não geram relação.
- **Instanciação:** `X()` em Python, `new X()` em TS/JS e o literal `S { .. }` em Rust são CALLS para o tipo (`Class`/`Struct`). Apontar para o construtor explícito do mesmo arquivo conta como diferença de granularidade.
- **IMPORTS** vai do arquivo que importa para o arquivo que define o módulo nomeado na declaração: `import`, `from … import`, `require` literal ou `use`.
  - Num barril, o consumidor importa o barril, e o barril importa a origem.
  - `mod x;` em Rust não é import.
  - `import pkg.mod` em Python não gera IMPORTS para `pkg/__init__.py`.
- Chamadas a builtins, à biblioteca padrão ou a dependências externas não fazem parte do julgamento.

### Tipos de caso

- **positive**: construção determinística.
  - Conjunto exato, julgado em mundo fechado: toda aresta dos tipos em `relations` que existir na fixture precisa estar em `expect`.
  - Casos sobre construções `unsupported` são permitidos. Medem a lacuna sem mudar a verdade do código.
- **negative**: armadilha de homônimo, sombreamento ou menção em string. Precisa listar as armadilhas em `forbid`. Também é julgado em mundo fechado.
- **inconclusive**: a análise estática não tem como saber o alvo.
  - A ferramenta não pode fabricar relação.
  - Precisa indicar a limitação. Esse sinal ainda não existe no produto (chega com [#9](https://github.com/juniormartinxo/cartoengram/issues/9)), então aparece como divergência conhecida.

### Classificação de cada relação

| Classe | Quando |
|---|---|
| Exata | Tipo, origem e destino idênticos. |
| Granularidade | O mesmo símbolo (arquivo, nome e linha) com outro label; a origem atribuída ao `File`; ou o construtor no lugar do tipo. É diferença de identidade, não ausência. Homônimos no mesmo arquivo (linhas diferentes) são símbolos distintos: uma aresta para o homônimo errado é indevida. |
| Ausente | Nenhuma das anteriores. |
| Indevida | Aresta observada sem expectativa correspondente. Só existe em mundo fechado. |

As armadilhas (`forbid`) só casam com o mesmo símbolo, sem atribuição ao arquivo nem troca pelo construtor.

O relatório publica duas taxas. As **estritas** contam só as relações exatas. As **com granularidade** contam também a granularidade como relação encontrada. Ausentes são os falsos negativos e indevidas são os falsos positivos, por linguagem, somando casos positivos e negativos.

`construct` numa relação sobrepõe a construção do caso nas métricas. Isso é usado quando a fixture mistura construções, por exemplo `obj.m()` com receptor inferido por atribuição dentro de um caso de chamada local.

Amostras reais são julgadas em mundo aberto: o relatório diz se o vínculo anotado existe e se alguma armadilha aparece. Elas não medem precisão.

## Política de mudanças

- Não regerar expectativas a partir da implementação.
- Não reclassificar um caso positivo como inconclusivo para fazê-lo passar.
- Não transformar skip em aprovação.
- Uma expectativa só muda quando a leitura do código mostrar que ela estava errada. A mudança vem com justificativa no commit e é revisada à parte.
- `baseline/known-failures.toml` lista as divergências reais da linha de base. A catraca (`--check`) falha em dois casos:
  - aparece uma divergência nova;
  - uma divergência conhecida some sem o arquivo ser atualizado.
  
  Corrigir o resolvedor e remover a linha correspondente é o fluxo esperado das tarefas [#12](https://github.com/juniormartinxo/cartoengram/issues/12)–[#16](https://github.com/juniormartinxo/cartoengram/issues/16).
- Os resultados medem só as construções e locais declarados. Não extrapolam para a qualidade global.
