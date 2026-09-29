# Revisão semântica da linha de base (2026-09-29)

Linha de base: [`report.md`](report.md), com 59 divergências registradas em [`known-failures.toml`](known-failures.toml).

A execução usou o cartoengram desta branch e o GitNexus 1.6.8 como comparador. Os repositórios reais estão fixados em GitNexus `06ce60be` e cartoengram `1ac4ce06`. Depois do review do PR #21, a regra de identidade do comparador passou a exigir o mesmo símbolo (arquivo, nome e linha) para granularidade e armadilhas, e o relatório passou a publicar as taxas estritas e com granularidade. A nova execução reproduziu as mesmas 59 divergências.

Cada divergência foi relida contra o código. Nenhuma expectativa mudou depois da execução. As expectativas estão congeladas desde o commit `e82843c`, anterior à primeira medição.

## Achados durante a preparação

- **Persistência quebrava no GitNexus atual.** O buffer pool fixo de 224 MiB estourava no `COPY` do `File.csv` (36 MB). Foi corrigido em `cefc5be`: o pool passou a acompanhar o maior CSV. Sem a correção, 14 amostras reais e as 20 consultas ficariam sem execução.
- **O comparador precisou de ajustes.** O GitNexus identifica símbolos como `Label:caminho:Dono.nome#aridade`, com `startLine` começando em 0, e o stdout de `gitnexus cypher` é cortado em 64 KiB num pipe. Os dois pontos foram tratados no executor (`f5f0e91`).

## Divergências por grupo

### Relações fabricadas pelo fallback que ignora o receptor

Cinco casos. A chamada é resolvida pelo nome do membro no escopo léxico, sem olhar o receptor (`crates/ingest/src/resolve/lookup.rs:502-519`), e gera uma aresta do método para ele mesmo:
- `this.items.push()` em `push`;
- `Math.round()` em `round`;
- `Date.now()` em `now`;
- `console.log()` em `log`;
- `super.speak()` em `speak`.

É o defeito de maior impacto para `impact`/`context`, porque inventa relações em código comum. Vai para as tarefas de qualificação por linguagem, [#13](https://github.com/juniormartinxo/cartoengram/issues/13)–[#15](https://github.com/juniormartinxo/cartoengram/issues/15).

### Declarado `supported`, mas falha

- **JavaScript `heranca`** (`js-heranca-super`): EXTENDS e `super.speak()` ausentes. `heritage_of` (`crates/ingest/src/parse.rs:363-375`) procura `extends_clause` dentro de `class_heritage`. Esse nó só existe na gramática TypeScript; em JavaScript, `class_heritage` é `extends` seguido da expressão. A declaração em `constructs.toml` veio da leitura do caminho TS e não foi alterada depois da execução. A correção fica com [#14](https://github.com/juniormartinxo/cartoengram/issues/14).

### Lacunas previstas (`unsupported` ou `limited`), agora medidas

| Lacuna | Casos | Tarefa |
|---|---|---|
| Receptor por atribuição | `py-*`, `ts-*`, `js-*`, `rs-*` | por linguagem |
| Tipo anotado | Python | [#12](https://github.com/juniormartinxo/cartoengram/issues/12) |
| Import default | TS/TSX | [#14](https://github.com/juniormartinxo/cartoengram/issues/14), [#15](https://github.com/juniormartinxo/cartoengram/issues/15) |
| Classe abstrata | TS, e também a amostra real `gn-heranca-abstrata` | [#14](https://github.com/juniormartinxo/cartoengram/issues/14) |
| CommonJS | JS | [#14](https://github.com/juniormartinxo/cartoengram/issues/14) |
| `.jsx` sem extensão no import | JS | [#14](https://github.com/juniormartinxo/cartoengram/issues/14) |
| `from pacote import submodulo` (IMPORTS vai para `__init__.py`, armadilha atingida) | Python | [#12](https://github.com/juniormartinxo/cartoengram/issues/12) |
| `use` de item, `pub use`, nome do crate e caminho qualificado | Rust: 7 de 11 amostras reais do cartoengram | [#13](https://github.com/juniormartinxo/cartoengram/issues/13) |
| Parâmetro que sombreia import (armadilha atingida) | JS | [#14](https://github.com/juniormartinxo/cartoengram/issues/14) |

### Sinal de limitação

Os seis casos inconclusivos passam sem relação fabricada, mas o produto ainda não indica a limitação. Isso fica com [#9](https://github.com/juniormartinxo/cartoengram/issues/9).

### Busca lexical

- **Resultado:** 4 de 10 nas consultas conceituais e 4 de 10 nos casos aceitos no SP5, que tinham dado 9 de 10 no modo híbrido. A meta da spec é pelo menos 9 de 10. A qualificação e a decisão sobre o modo ficam com [#16](https://github.com/juniormartinxo/cartoengram/issues/16) (depois de [#11](https://github.com/juniormartinxo/cartoengram/issues/11)).
- **Possíveis relevantes fora dos conjuntos anotados.** Os conjuntos não foram ampliados depois da execução. Cabe à [#16](https://github.com/juniormartinxo/cartoengram/issues/16) decidir, com justificativa no código, se estes itens entram:
  - c02: `gitnexus/src/storage/index-lock.ts` e `gitnexus/src/core/group/group-lock.ts` também implementam locks;
  - sp5-01: o arquivo `git-staleness.ts` aparece em 2º, mas o alvo anotado no SP5 era o símbolo `checkStaleness`.
- **Comparador.** A coluna do GitNexus na busca é informativa. O payload do `gitnexus query` vem agrupado por processos, e o executor lista os símbolos na ordem em que aparecem.

## Sem amostra

A seção "Construções declaradas sem amostra" do relatório lista os pares (linguagem, construção) declarados como suportados ou limitados que não têm caso nem amostra. Eles estão reportados como ausência de amostra, não como aprovação.
