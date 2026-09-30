# Linha de base do corpus de qualificação

- Data: 2026-09-29
- Escopo: casos sintéticos, repositórios reais e busca
- cartoengram: `cartoengram 0.1.0`
- GitNexus (comparador): `1.6.8`
- Commit do corpus: `7e8a68498ba3512451499096291ffa2fa7402eaa`
- Repositório `gitnexus` em `06ce60beb67494cac7801c0bdf97a4e9a4b65862` — análise: ok; GitNexus: ok
- Repositório `cartoengram` em `1ac4ce060668edbd46d3beb44745c1cc6da57cd4` — análise: ok; GitNexus: ok
- Divergências: 59

> As amostras e casos medem só o que declaram: não são estimativa de precisão global. Casos sintéticos são julgados em mundo fechado (toda aresta dos tipos julgados precisa estar prevista); amostras reais, em mundo aberto (só o vínculo anotado e as armadilhas). "Granularidade" é a mesma relação noutra identidade — os mesmos símbolos (arquivo, nome e linha) com outro label, o construtor no lugar do tipo, ou a origem atribuída ao arquivo; homônimos no mesmo arquivo são símbolos distintos. As taxas estritas contam só relações exatas; as "c/ gran." contam também a granularidade como relação encontrada. O GitNexus é comparador, não gabarito.

## Todos os casos sintéticos por linguagem

| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |
|---|---|---|---|---|---|---|---|---|---|---|
| javascript | 15 | 8 | 1 | 6 | 3 | 0 | 67% | 75% | 53% | 60% |
| python | 24 | 19 | 0 | 5 | 1 | 0 | 95% | 95% | 79% | 79% |
| rust | 19 | 10 | 0 | 9 | 0 | 0 | 100% | 100% | 53% | 53% |
| tsx | 14 | 13 | 0 | 1 | 0 | 0 | 100% | 100% | 93% | 93% |
| typescript | 23 | 19 | 0 | 4 | 3 | 0 | 86% | 86% | 83% | 83% |

## Casos sintéticos positivos por linguagem

| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |
|---|---|---|---|---|---|---|---|---|---|---|
| javascript | 15 | 8 | 1 | 6 | 2 | 0 | 73% | 82% | 53% | 60% |
| python | 21 | 16 | 0 | 5 | 1 | 0 | 94% | 94% | 76% | 76% |
| rust | 17 | 10 | 0 | 7 | 0 | 0 | 100% | 100% | 59% | 59% |
| tsx | 11 | 10 | 0 | 1 | 0 | 0 | 100% | 100% | 91% | 91% |
| typescript | 22 | 18 | 0 | 4 | 2 | 0 | 90% | 90% | 82% | 82% |

## Casos sintéticos positivos por construção

| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |
|---|---|---|---|---|---|---|---|---|---|---|
| javascript / chamada-local | 2 | 2 | 0 | 0 | 1 | 0 | 67% | 67% | 100% | 100% |
| javascript / commonjs-require | 2 | 1 | 0 | 1 | 0 | 0 | 100% | 100% | 50% | 50% |
| javascript / heranca | 2 | 0 | 0 | 2 | 1 | 0 | 0% | 0% | 0% | 0% |
| javascript / import-default | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| javascript / import-entre-arquivos | 4 | 3 | 0 | 1 | 0 | 0 | 100% | 100% | 75% | 75% |
| javascript / instanciacao | 1 | 0 | 1 | 0 | 0 | 0 | 0% | 100% | 0% | 100% |
| javascript / jsx-consumidor | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| javascript / receptor-por-atribuicao | 2 | 0 | 0 | 2 | 0 | 0 | — | — | 0% | 0% |
| python / chamada-local | 2 | 2 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| python / heranca | 2 | 2 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| python / import-de-modulo-qualificado | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| python / import-de-submodulo | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| python / import-entre-arquivos | 8 | 8 | 0 | 0 | 1 | 0 | 89% | 89% | 100% | 100% |
| python / instanciacao | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| python / receptor-por-atribuicao | 3 | 0 | 0 | 3 | 0 | 0 | — | — | 0% | 0% |
| python / tipo-anotado | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| rust / caminho-qualificado | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| rust / chamada-local | 2 | 2 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| rust / funcao-associada | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| rust / instanciacao | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| rust / receptor-por-atribuicao | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| rust / reexport | 4 | 2 | 0 | 2 | 0 | 0 | 100% | 100% | 50% | 50% |
| rust / trait-impl | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| rust / use-entre-modulos | 4 | 2 | 0 | 2 | 0 | 0 | 100% | 100% | 50% | 50% |
| rust / use-pelo-nome-do-crate | 2 | 1 | 0 | 1 | 0 | 0 | 100% | 100% | 50% | 50% |
| tsx / import-default | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| tsx / import-entre-arquivos | 6 | 6 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| tsx / jsx-consumidor | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| tsx / jsx-membro-namespace | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript / alias-tsconfig | 2 | 2 | 0 | 0 | 1 | 0 | 67% | 67% | 100% | 100% |
| typescript / chamada-local | 2 | 2 | 0 | 0 | 1 | 0 | 67% | 67% | 100% | 100% |
| typescript / classe-abstrata | 2 | 1 | 0 | 1 | 0 | 0 | 100% | 100% | 50% | 50% |
| typescript / heranca | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript / import-default | 1 | 0 | 0 | 1 | 0 | 0 | — | — | 0% | 0% |
| typescript / import-entre-arquivos | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript / import-namespace | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript / instanciacao | 1 | 1 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript / receptor-por-atribuicao | 2 | 0 | 0 | 2 | 0 | 0 | — | — | 0% | 0% |
| typescript / reexport | 5 | 5 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |

## Casos negativos e inconclusivos por linguagem

| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |
|---|---|---|---|---|---|---|---|---|---|---|
| javascript | 0 | 0 | 0 | 0 | 1 | 0 | 0% | 0% | — | — |
| python | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| rust | 2 | 0 | 0 | 2 | 0 | 0 | — | — | 0% | 0% |
| tsx | 3 | 3 | 0 | 0 | 0 | 0 | 100% | 100% | 100% | 100% |
| typescript | 1 | 1 | 0 | 0 | 1 | 0 | 50% | 50% | 100% | 100% |

## Amostras reais por linguagem (mundo aberto: sem precisão)

| Escopo | Esperadas | Exatas | Granularidade | Ausentes (FN) | Indevidas (FP) | Não executadas | Precisão estrita | Precisão c/ gran. | Recall estrito | Recall c/ gran. |
|---|---|---|---|---|---|---|---|---|---|---|
| rust | 11 | 4 | 0 | 7 | 0 | 0 | — | — | 36% | 36% |
| tsx | 6 | 6 | 0 | 0 | 0 | 0 | — | — | 100% | 100% |
| typescript | 8 | 7 | 0 | 1 | 0 | 0 | — | — | 88% | 88% |

## Construções declaradas sem amostra

- javascript / alvo-ambiguo
- javascript / homonimo
- javascript / import-namespace
- javascript / jsx-membro-namespace
- javascript / jsx-tag-intrinseca
- tsx / alias-tsconfig
- tsx / dinamico
- tsx / heranca
- tsx / import-namespace
- tsx / instanciacao
- tsx / reexport
- tsx / sombreamento
- typescript / alvo-ambiguo

## Casos

| Caso | Tipo | Suporte | Esperadas | Exatas | Gran. | Ausentes | Indevidas | Armadilhas | Limitação | GitNexus (exatas/gran./ausentes/indevidas) |
|---|---|---|---|---|---|---|---|---|---|---|
| js-chamada-local | positivo | Supported | 5 | 2 | 1 | 2 | 1 | 0 | — | 5/0/0/1 |
| js-commonjs-require | positivo | Unsupported | 2 | 1 | 0 | 1 | 0 | 0 | — | 2/0/0/0 |
| js-esm-default-nomeado | positivo | Limited | 3 | 3 | 0 | 0 | 0 | 0 | — | 3/0/0/0 |
| js-heranca-super | positivo | Supported | 3 | 1 | 0 | 2 | 1 | 0 | — | 3/0/0/0 |
| js-jsx-em-js | positivo | Supported | 2 | 1 | 0 | 1 | 0 | 0 | — | 2/0/0/0 |
| js-parametro-sombreia-import | negativo | Unsupported | 0 | 0 | 0 | 0 | 1 | 1 | — | 0/0/0/1 |
| js-require-dinamico | inconclusivo | Limited | 0 | 0 | 0 | 0 | 0 | 0 | sem sinal | 0/0/0/0 |
| py-chamada-local | positivo | Supported | 4 | 3 | 0 | 1 | 0 | 0 | — | 3/0/1/0 |
| py-duck-typing | inconclusivo | Limited | 0 | 0 | 0 | 0 | 0 | 0 | sem sinal | 0/0/0/0 |
| py-getattr-dinamico | inconclusivo | Limited | 1 | 1 | 0 | 0 | 0 | 0 | sem sinal | 0/0/1/0 |
| py-heranca-mro | positivo | Supported | 3 | 3 | 0 | 0 | 0 | 0 | — | 3/0/0/0 |
| py-homonimo-nao-importado | negativo | Supported | 1 | 1 | 0 | 0 | 0 | 0 | — | 1/0/0/0 |
| py-import-entre-arquivos | positivo | Supported | 7 | 6 | 0 | 1 | 1 | 1 | — | 5/0/2/0 |
| py-receptor-atribuicao | positivo | Unsupported | 5 | 3 | 0 | 2 | 0 | 0 | — | 3/0/2/0 |
| py-sombreamento-import | negativo | Supported | 1 | 1 | 0 | 0 | 0 | 0 | — | 1/0/0/0 |
| py-tipo-anotado | positivo | Unsupported | 2 | 1 | 0 | 1 | 0 | 0 | — | 2/0/0/0 |
| rs-caminho-qualificado | positivo | Unsupported | 1 | 0 | 0 | 1 | 0 | 0 | — | 1/0/0/0 |
| rs-chamada-local | positivo | Supported | 5 | 4 | 0 | 1 | 0 | 0 | — | 0/5/0/0 |
| rs-homonimo-modulos | negativo | Limited | 2 | 0 | 0 | 2 | 0 | 0 | — | 2/0/0/0 |
| rs-ponteiro-funcao | inconclusivo | Limited | 0 | 0 | 0 | 0 | 0 | 0 | sem sinal | 0/0/0/0 |
| rs-pub-use-reexport | positivo | Unsupported | 6 | 3 | 0 | 3 | 0 | 0 | — | 3/0/3/0 |
| rs-trait-impl | positivo | Supported | 1 | 1 | 0 | 0 | 0 | 0 | — | 1/0/0/0 |
| rs-use-entre-modulos | positivo | Limited | 4 | 2 | 0 | 2 | 0 | 0 | — | 4/0/0/0 |
| ts-acesso-dinamico | inconclusivo | Limited | 0 | 0 | 0 | 0 | 0 | 0 | sem sinal | 0/0/0/0 |
| ts-alias-tsconfig | positivo | Supported | 2 | 2 | 0 | 0 | 1 | 0 | — | 2/0/0/1 |
| ts-chamada-local | positivo | Supported | 5 | 3 | 0 | 2 | 1 | 0 | — | 5/0/0/1 |
| ts-classe-abstrata | positivo | Unsupported | 2 | 1 | 0 | 1 | 0 | 0 | — | 2/0/0/0 |
| ts-heranca-interface | positivo | Supported | 4 | 4 | 0 | 0 | 0 | 0 | — | 4/0/0/0 |
| ts-import-nomeado-alias-namespace | positivo | Supported | 4 | 3 | 0 | 1 | 0 | 0 | — | 3/0/1/0 |
| ts-nome-global-nao-importado | negativo | Supported | 0 | 0 | 0 | 0 | 0 | 0 | — | 0/0/0/0 |
| ts-reexport-barril | positivo | Supported | 5 | 5 | 0 | 0 | 0 | 0 | — | 5/0/0/0 |
| ts-sombreamento-local | negativo | Limited | 1 | 1 | 0 | 0 | 1 | 0 | — | 1/0/0/1 |
| tsx-componente-dinamico | inconclusivo | Limited | 0 | 0 | 0 | 0 | 0 | 0 | sem sinal | 0/0/0/0 |
| tsx-consumidor-jsx | positivo | Supported | 2 | 2 | 0 | 0 | 0 | 0 | — | 2/0/0/0 |
| tsx-homonimo-outro-arquivo | negativo | Supported | 2 | 2 | 0 | 0 | 0 | 0 | — | 2/0/0/0 |
| tsx-hook-e-componente | positivo | Supported | 3 | 3 | 0 | 0 | 0 | 0 | — | 3/0/0/0 |
| tsx-jsx-aninhado-default | positivo | Supported | 4 | 3 | 0 | 1 | 0 | 0 | — | 3/0/1/0 |
| tsx-jsx-membro-namespace | positivo | Supported | 2 | 2 | 0 | 0 | 0 | 0 | — | 2/0/0/0 |
| tsx-tag-intrinseca | negativo | Supported | 1 | 1 | 0 | 0 | 0 | 0 | — | 1/0/0/0 |

### Detalhe das divergências dos casos

**js-chamada-local** (javascript, chamada-local)

- ausente: `CALLS Function:queue.js:fill@20 -> Method:queue.js:push@10`
- ausente: `CALLS Function:queue.js:fill@20 -> Method:queue.js:size@15`
- granularidade: `CALLS Function:queue.js:fill@20 -> Class:queue.js:Queue@5` — Class:queue.js:Queue@5 ≈ Constructor:queue.js:constructor@6
- indevida: `CALLS Method:queue.js:push@10 -> Method:queue.js:push@10`

**js-commonjs-require** (javascript, commonjs-require)

- ausente: `IMPORTS File:main.js -> File:util.js`

**js-heranca-super** (javascript, heranca)

- ausente: `CALLS Method:dog.js:speak@4 -> Method:animal.js:speak@2`
- ausente: `EXTENDS Class:dog.js:Dog@3 -> Class:animal.js:Animal@1`
- indevida: `CALLS Method:dog.js:speak@4 -> Method:dog.js:speak@4`

**js-jsx-em-js** (javascript, jsx-consumidor)

- ausente: `IMPORTS File:Header.jsx -> File:Badge.jsx`

**js-parametro-sombreia-import** (javascript, sombreamento)

- indevida: `CALLS Function:task.js:withTransport@3 -> Function:notify.js:send@1` **(armadilha)**

**js-require-dinamico** (javascript, dinamico)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**py-chamada-local** (python, chamada-local)

- ausente: `CALLS Function:app.py:build@16 -> Method:app.py:render@9`

**py-duck-typing** (python, alvo-ambiguo)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**py-getattr-dinamico** (python, dinamico)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**py-import-entre-arquivos** (python, import-entre-arquivos)

- ausente: `CALLS Function:pkg/views.py:banner@9 -> Function:pkg/util.py:shout@5`
- indevida: `IMPORTS File:pkg/views.py -> File:pkg/__init__.py` **(armadilha)**

**py-receptor-atribuicao** (python, receptor-por-atribuicao)

- ausente: `CALLS Function:billing.py:invoice_total@4 -> Method:models.py:total@2`
- ausente: `CALLS Function:billing.py:receipt_total@9 -> Method:models.py:total@7`

**py-tipo-anotado** (python, tipo-anotado)

- ausente: `CALLS Function:service.py:lookup@4 -> Method:repo.py:find@2`

**rs-caminho-qualificado** (rust, caminho-qualificado)

- ausente: `CALLS Function:src/lib.rs:total@3 -> Function:src/math.rs:add@1`

**rs-chamada-local** (rust, chamada-local)

- ausente: `CALLS Function:src/lib.rs:count_twice@24 -> Method:src/lib.rs:bump@10`

**rs-homonimo-modulos** (rust, homonimo)

- ausente: `CALLS Function:src/lib.rs:run@6 -> Function:src/fast.rs:compute@1`
- ausente: `IMPORTS File:src/lib.rs -> File:src/fast.rs`

**rs-ponteiro-funcao** (rust, alvo-ambiguo)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**rs-pub-use-reexport** (rust, reexport)

- ausente: `IMPORTS File:src/app.rs -> File:src/lib.rs`
- ausente: `IMPORTS File:src/bin/tool.rs -> File:src/lib.rs`
- ausente: `IMPORTS File:src/lib.rs -> File:src/inner.rs`

**rs-use-entre-modulos** (rust, use-entre-modulos)

- ausente: `IMPORTS File:src/lib.rs -> File:src/text.rs`
- ausente: `IMPORTS File:src/lib.rs -> File:src/util.rs`

**ts-acesso-dinamico** (typescript, dinamico)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**ts-alias-tsconfig** (typescript, alias-tsconfig)

- indevida: `CALLS Function:src/core/clock.ts:now@1 -> Function:src/core/clock.ts:now@1`

**ts-chamada-local** (typescript, chamada-local)

- ausente: `CALLS Function:cart.ts:checkout@21 -> Method:cart.ts:add@8`
- ausente: `CALLS Function:cart.ts:checkout@21 -> Method:cart.ts:total@12`
- indevida: `CALLS Function:cart.ts:round@1 -> Function:cart.ts:round@1`

**ts-classe-abstrata** (typescript, classe-abstrata)

- ausente: `EXTENDS Class:job.ts:Backup@9 -> Class:job.ts:Job@1`

**ts-import-nomeado-alias-namespace** (typescript, import-entre-arquivos)

- ausente: `CALLS Function:calc.ts:compute@4 -> Function:math.ts:neg@9`

**ts-sombreamento-local** (typescript, sombreamento)

- indevida: `CALLS Function:log.ts:log@1 -> Function:log.ts:log@1`

**tsx-componente-dinamico** (tsx, alvo-ambiguo)

- limitação: indisponível: o produto ainda não indica limitação por consulta (CRT-9)

**tsx-jsx-aninhado-default** (tsx, jsx-consumidor)

- ausente: `CALLS Function:Page.tsx:Page@4 -> Function:Card.tsx:Card@1`

## Amostras reais

| Amostra | Repo | Linguagem | Construção | Relação esperada | cartoengram | GitNexus |
|---|---|---|---|---|---|---|
| gn-jsx-header | gitnexus | tsx | jsx-consumidor | `CALLS Function:gitnexus-web/src/App.tsx:AppContent@54 -> Function:gitnexus-web/src/components/Header.tsx:Header@56` | exact | exact |
| gn-jsx-statusbar | gitnexus | tsx | jsx-consumidor | `CALLS Function:gitnexus-web/src/App.tsx:AppContent@54 -> Function:gitnexus-web/src/components/StatusBar.tsx:StatusBar@7` | exact | exact |
| gn-jsx-filetree | gitnexus | tsx | jsx-consumidor | `CALLS Function:gitnexus-web/src/App.tsx:AppContent@54 -> Function:gitnexus-web/src/components/FileTreePanel.tsx:FileTreePanel@221` | exact | exact |
| gn-jsx-local | gitnexus | tsx | jsx-consumidor | `CALLS Function:gitnexus-web/src/App.tsx:App@473 -> Function:gitnexus-web/src/App.tsx:AppContent@54` | exact | exact |
| gn-tsx-chamada-importada | gitnexus | tsx | import-entre-arquivos | `CALLS Function:gitnexus-web/src/App.tsx:AppContent@54 -> Function:gitnexus-web/src/lib/graph-load-decision.ts:parseSkipGraphParam@78` | exact | exact |
| gn-tsx-import-componente | gitnexus | tsx | import-entre-arquivos | `IMPORTS File:gitnexus-web/src/App.tsx -> File:gitnexus-web/src/components/Header.tsx` | exact | exact |
| gn-reexport-reset | gitnexus | typescript | reexport | `CALLS Function:gitnexus/src/cli/auto-sync.ts:autoSyncCommand@14 -> Function:gitnexus/src/core/auto-sync/state.ts:resetAutoSyncState@41` | exact | exact |
| gn-reexport-config | gitnexus | typescript | reexport | `CALLS Function:gitnexus/src/cli/auto-sync.ts:initWatchConfig@88 -> Function:gitnexus/src/core/auto-sync/config.ts:getAutoSyncConfigPath@61` | exact | exact |
| gn-import-barril | gitnexus | typescript | reexport | `IMPORTS File:gitnexus/src/cli/auto-sync.ts -> File:gitnexus/src/core/auto-sync/index.ts` | exact | exact |
| gn-reexport-arquivo | gitnexus | typescript | reexport | `IMPORTS File:gitnexus/src/core/auto-sync/index.ts -> File:gitnexus/src/core/auto-sync/state.ts` | exact | exact |
| gn-chamada-entre-arquivos | gitnexus | typescript | import-entre-arquivos | `CALLS Method:gitnexus/src/core/group/service.ts:groupStatus@877 -> Function:gitnexus/src/core/git-staleness.ts:checkStaleness@88` | exact | exact |
| gn-import-staleness | gitnexus | typescript | import-entre-arquivos | `IMPORTS File:gitnexus/src/core/group/service.ts -> File:gitnexus/src/core/git-staleness.ts` | exact | exact |
| gn-heranca-concreta | gitnexus | typescript | heranca | `EXTENDS Class:gitnexus/src/server/validation.ts:ForbiddenError@38 -> Class:gitnexus/src/server/validation.ts:BadRequestError@29` | exact | exact |
| gn-heranca-abstrata | gitnexus | typescript | classe-abstrata | `EXTENDS Class:gitnexus/src/core/ingestion/cfg/visitors/go-harvest.ts:GoHarvester@98 -> Class:gitnexus/src/core/ingestion/cfg/visitors/scope-tree-harvest.ts:ScopeTreeHarvester@55` | missing | exact |
| ce-caminho-qualificado-context | cartoengram | rust | caminho-qualificado | `CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/mcp/src/cli_bridge.rs:context@37` | missing | exact |
| ce-caminho-qualificado-cypher | cartoengram | rust | caminho-qualificado | `CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/mcp/src/cli_bridge.rs:cypher@75` | missing | exact |
| ce-use-crate-reexport | cartoengram | rust | use-pelo-nome-do-crate | `CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/store/src/registry.rs:registry_dir@16` | exact | exact |
| ce-chamada-local | cartoengram | rust | chamada-local | `CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/cli/src/main.rs:print_list@619` | exact | exact |
| ce-import-crate | cartoengram | rust | use-pelo-nome-do-crate | `IMPORTS File:crates/cli/src/main.rs -> File:crates/store/src/lib.rs` | missing | missing |
| ce-pub-use | cartoengram | rust | reexport | `IMPORTS File:crates/store/src/lib.rs -> File:crates/store/src/registry.rs` | missing | exact |
| ce-use-modulo | cartoengram | rust | use-entre-modulos | `IMPORTS File:crates/mcp/src/cli_bridge.rs -> File:crates/mcp/src/repos.rs` | missing | exact |
| ce-chamada-local-bridge | cartoengram | rust | chamada-local | `CALLS Function:crates/mcp/src/cli_bridge.rs:context@37 -> Function:crates/mcp/src/cli_bridge.rs:run_sync@22` | exact | exact |
| ce-funcao-associada-importada | cartoengram | rust | use-entre-modulos | `CALLS Function:crates/mcp/src/cli_bridge.rs:run_sync@22 -> Method:crates/mcp/src/repos.rs:new@152` | missing | missing |
| ce-caminho-qualificado-crate | cartoengram | rust | caminho-qualificado | `CALLS Function:crates/mcp/src/cli_bridge.rs:context@37 -> Function:crates/mcp/src/tools/context.rs:run@99` | missing | missing |
| ce-self-metodo | cartoengram | rust | chamada-local | `CALLS Method:crates/mcp/src/repos.rs:resolve@250 -> Method:crates/mcp/src/repos.rs:open_entry@306` | exact | granularity |

## Busca

### `conceituais` — 4/10 com resultado relevante no top 5

- Modo declarado: lexical · observado: BM25-only — run `cartoengram analyze --embeddings` for semantic search
- Origem: corpus T01 (#2), anotado em 2026-09-29

| Consulta | cartoengram | GitNexus | Top do cartoengram |
|---|---|---|---|
| c01 — limit how many requests a client can make to an http route | ✗ | ✗ | File http-consumer-signals.test.ts (gitnexus/test/unit/group/http-consumer-signals.test.ts)<br>File rate-limit.test.ts (gitnexus/test/unit/rate-limit.test.ts)<br>Method scan (gitnexus/src/core/group/extractors/http-patterns/python.ts)<br>File sse-harness.ts (gitnexus/test/helpers/sse-harness.ts)<br>File python.ts (gitnexus/src/core/group/extractors/http-patterns/python.ts) |
| c02 — acquire an exclusive lock file so two processes do not run at once | ✗ | ✗ | File analyze-index-lock-concurrency.test.ts (gitnexus/test/integration/analyze-index-lock-concurrency.test.ts)<br>File write-lock-required.test.ts (gitnexus/test/unit/write-lock-required.test.ts)<br>File index-lock-child.mjs (gitnexus/test/fixtures/index-lock-child.mjs)<br>File group-lock.ts (gitnexus/src/core/group/group-lock.ts)<br>File index-lock.ts (gitnexus/src/storage/index-lock.ts) |
| c03 — cluster the code graph into communities | ✗ | ✗ | File cluster-enricher.ts (gitnexus/src/core/ingestion/cluster-enricher.ts)<br>File cluster-enricher.ts (gitnexus-web/src/core/ingestion/cluster-enricher.ts)<br>Function enrichClustersBatch (gitnexus/src/core/ingestion/cluster-enricher.ts)<br>File graph.ts (gitnexus-web/test/fixtures/graph.ts)<br>Function createProcessNode (gitnexus-web/test/fixtures/graph.ts) |
| c04 — normalize the backend server address typed by the user | ✗ | ✗ | Function startOnFreePort (gitnexus/test/unit/mcp-http-transport.test.ts)<br>Function evalServerCommand (gitnexus/src/cli/eval-server.ts)<br>Function emitPhpScopeCaptures (gitnexus/src/core/ingestion/languages/php/captures.ts)<br>Function createMCPServer (gitnexus/src/mcp/server.ts)<br>File asyncapi-document.test.ts (gitnexus/test/unit/asyncapi-document.test.ts) |
| c05 — turn the server connection response into a graph for the UI | ✗ | ✗ | File server-connection.test.ts (gitnexus-web/test/unit/server-connection.test.ts)<br>File server-connect.spec.ts (gitnexus-web/e2e/server-connect.spec.ts)<br>File backend-client.ts (gitnexus-web/src/services/backend-client.ts)<br>File heartbeat-reconnect.spec.ts (gitnexus-web/e2e/heartbeat-reconnect.spec.ts)<br>File switch-repo-url.test.tsx (gitnexus-web/test/unit/switch-repo-url.test.tsx) |
| c06 — error raised when the worker pool fails to dispatch a job | ✓ 1º | ✗ | Class WorkerPoolDispatchError (gitnexus/src/core/ingestion/workers/worker-pool.ts)<br>File worker-pool.ts (gitnexus/src/core/ingestion/workers/worker-pool.ts)<br>Function dispatchGroupsInner (gitnexus/src/core/ingestion/workers/worker-pool.ts)<br>Function createWorkerPool (gitnexus/src/core/ingestion/workers/worker-pool.ts)<br>Function runWorker (gitnexus/src/core/ingestion/workers/worker-pool.ts) |
| c07 — reject clone directories outside the configured root | ✓ 3º | ✗ | File upload-paths.ts (gitnexus/src/server/upload-paths.ts)<br>File git-clone.test.ts (gitnexus/test/unit/git-clone.test.ts)<br>Function resolveConfiguredCloneRoot (gitnexus/src/core/auto-sync/path-security.ts)<br>File git-clone.ts (gitnexus/src/server/git-clone.ts)<br>Function cacheDirectory (gitnexus/src/core/analyzer-identity.ts) |
| c08 — format the output of detect changes for the terminal | ✓ 2º | ✗ | File detect-changes-format.test.ts (gitnexus/test/unit/detect-changes-format.test.ts)<br>File detect-changes-format.ts (gitnexus/src/cli/detect-changes-format.ts)<br>Function formatDetectChangesResult (gitnexus/src/cli/detect-changes-format.ts)<br>Function detectChangesCommand (gitnexus/src/cli/tool.ts)<br>File eval-formatters.test.ts (gitnexus/test/unit/eval-formatters.test.ts) |
| c09 — decide whether the graph should be skipped based on the url | ✓ 2º | ✗ | Function connectToServer (gitnexus-web/src/services/backend-client.ts)<br>File graph-load-decision.ts (gitnexus-web/src/lib/graph-load-decision.ts)<br>File graph-load-decision.test.ts (gitnexus-web/test/unit/graph-load-decision.test.ts)<br>File multi-verb-route-identity.test.ts (gitnexus/test/integration/multi-verb-route-identity.test.ts)<br>File tree-view.spec.ts (gitnexus-web/e2e/tree-view.spec.ts) |
| c10 — restore the previously selected repository from url parameters | ✗ | ✗ | Method selectToolRepository (gitnexus/src/mcp/repository-policy.ts)<br>File repository-policy.ts (gitnexus/src/mcp/repository-policy.ts)<br>Class McpRepositoryPolicy (gitnexus/src/mcp/repository-policy.ts)<br>Method get (gitnexus/src/mcp/repository-policy.ts)<br>Method scopeBackend (gitnexus/src/mcp/repository-policy.ts) |

### `sp5-aceitas` — 4/10 com resultado relevante no top 5

- Modo declarado: lexical · observado: BM25-only — run `cartoengram analyze --embeddings` for semantic search
- Origem: aceitação SP5 (2026-07-11, commit 8b5968e), modo híbrido na época

| Consulta | cartoengram | GitNexus | Top do cartoengram |
|---|---|---|---|
| sp5-01 — check if the index is stale compared to git head | ✗ | ✓ 3º | File staleness.test.ts (gitnexus/test/unit/staleness.test.ts)<br>File git-staleness.ts (gitnexus/src/core/git-staleness.ts)<br>File staleness-status.ts (gitnexus/src/core/staleness-status.ts)<br>Function checkCwdMatch (gitnexus/src/core/git-staleness.ts)<br>File staleness-fallback.test.ts (gitnexus/test/unit/staleness-fallback.test.ts) |
| sp5-02 — merge bm25 and semantic results with RRF | ✓ 2º | ✓ 2º | File hybrid-search.test.ts (gitnexus/test/unit/hybrid-search.test.ts)<br>Function mergeWithRRF (gitnexus/src/core/search/hybrid-search.ts)<br>File hybrid-search.ts (gitnexus/src/core/search/hybrid-search.ts)<br>Function hybridSearch (gitnexus/src/core/search/hybrid-search.ts)<br>Interface HybridSearchResult (gitnexus/src/core/search/hybrid-search.ts) |
| sp5-03 — compute cosine distance between embedding vectors | ✓ 5º | ✗ | File exact-search.ts (gitnexus/src/core/embeddings/exact-search.ts)<br>File config.ts (gitnexus/src/core/embeddings/config.ts)<br>Function rankExactEmbeddingRows (gitnexus/src/core/embeddings/exact-search.ts)<br>File exact-search.test.ts (gitnexus/test/unit/exact-search.test.ts)<br>Function cosineDistance (gitnexus/src/core/embeddings/exact-search.ts) |
| sp5-04 — create full text search indexes | ✓ 4º | ✗ | File fts-indexes.test.ts (gitnexus/test/unit/fts-indexes.test.ts)<br>Interface CreateSearchFTSIndexesOptions (gitnexus/src/core/search/fts-indexes.ts)<br>File run-analyze-fts-crash-marker.test.ts (gitnexus/test/unit/run-analyze-fts-crash-marker.test.ts)<br>Function createSearchFTSIndexes (gitnexus/src/core/search/fts-indexes.ts)<br>Function buildSearchIndexesOrDegrade (gitnexus/src/core/search/fts-indexes.ts) |
| sp5-05 — decide whether embedding generation should run | ✗ | ✗ | File embedding-mode.ts (gitnexus/src/core/embedding-mode.ts)<br>Interface EmbeddingMode (gitnexus/src/core/embedding-mode.ts)<br>Function decideEmbeddingResume (gitnexus/src/core/embedding-checkpoint.ts)<br>File embed-run-outcome.ts (gitnexus/src/server/embed-run-outcome.ts)<br>Function resolveEmbedRunOutcome (gitnexus/src/server/embed-run-outcome.ts) |
| sp5-06 — detect circular file imports in the graph | ✗ | ✗ | File analyze-worker-ipc.test.ts (gitnexus/test/unit/analyze-worker-ipc.test.ts)<br>File graph-sort.ts (gitnexus/src/core/ingestion/utils/graph-sort.ts)<br>Function expandCopies (gitnexus/src/core/ingestion/cobol/cobol-copy-expander.ts)<br>File implicit-imports.ts (gitnexus/src/core/ingestion/languages/swift/implicit-imports.ts)<br>Function checkCommand (gitnexus/src/cli/tool.ts) |
| sp5-07 — chunk source code for embeddings | ✗ | ✗ | File analyze-embeddings-limit.test.ts (gitnexus/test/unit/analyze-embeddings-limit.test.ts)<br>File embedding-seed.ts (gitnexus/test/helpers/embedding-seed.ts)<br>Function loadCachedEmbeddings (gitnexus/src/core/lbug/lbug-adapter.ts)<br>File text-generator.ts (gitnexus/src/core/embeddings/text-generator.ts)<br>File useAppState.tsx (gitnexus-web/src/hooks/useAppState.tsx) |
| sp5-08 — rename a symbol across multiple files | ✓ 2º | ✗ | File rename-edit-report.test.ts (gitnexus/test/unit/rename-edit-report.test.ts)<br>Method rename (gitnexus/src/mcp/local/local-backend.ts)<br>Function uniqueClassAcross (gitnexus/src/core/ingestion/scope-resolution/passes/receiver-bound-calls.ts)<br>File parse-diff-hunks.test.ts (gitnexus/test/unit/parse-diff-hunks.test.ts)<br>Function resolveAcrossMembers (gitnexus/src/core/group/cross-trace.ts) |
| sp5-09 — mcp tool definitions exposed to agents | ✗ | ✗ | Function foldNumericToolArgumentAliases (gitnexus/src/mcp/tool-arguments.ts)<br>File server.ts (gitnexus/src/mcp/server.ts)<br>File tool-arguments.ts (gitnexus/src/mcp/tool-arguments.ts)<br>Function getEditorTargets (gitnexus/src/cli/editor-targets.ts)<br>Function normalizeToolParams (gitnexus/src/mcp/local/local-backend.ts) |
| sp5-10 — resolve repository name from the registry | ✗ | ✗ | File repository-policy.ts (gitnexus/src/mcp/repository-policy.ts)<br>Method selectToolRepository (gitnexus/src/mcp/local/local-backend.ts)<br>Function createMcpRepositoryPolicy (gitnexus/src/mcp/repository-policy.ts)<br>Class McpRepositoryPolicy (gitnexus/src/mcp/repository-policy.ts)<br>File storage-resolver.ts (gitnexus/src/storage/storage-resolver.ts) |

## Divergências (59)

- `case/js-chamada-local/granularity/CALLS Function:queue.js:fill@20 -> Class:queue.js:Queue@5`
- `case/js-chamada-local/missing/CALLS Function:queue.js:fill@20 -> Method:queue.js:push@10`
- `case/js-chamada-local/missing/CALLS Function:queue.js:fill@20 -> Method:queue.js:size@15`
- `case/js-chamada-local/unexpected/CALLS Method:queue.js:push@10 -> Method:queue.js:push@10`
- `case/js-commonjs-require/missing/IMPORTS File:main.js -> File:util.js`
- `case/js-heranca-super/missing/CALLS Method:dog.js:speak@4 -> Method:animal.js:speak@2`
- `case/js-heranca-super/missing/EXTENDS Class:dog.js:Dog@3 -> Class:animal.js:Animal@1`
- `case/js-heranca-super/unexpected/CALLS Method:dog.js:speak@4 -> Method:dog.js:speak@4`
- `case/js-jsx-em-js/missing/IMPORTS File:Header.jsx -> File:Badge.jsx`
- `case/js-parametro-sombreia-import/unexpected/CALLS Function:task.js:withTransport@3 -> Function:notify.js:send@1`
- `case/js-require-dinamico/limitation-signal`
- `case/py-chamada-local/missing/CALLS Function:app.py:build@16 -> Method:app.py:render@9`
- `case/py-duck-typing/limitation-signal`
- `case/py-getattr-dinamico/limitation-signal`
- `case/py-import-entre-arquivos/missing/CALLS Function:pkg/views.py:banner@9 -> Function:pkg/util.py:shout@5`
- `case/py-import-entre-arquivos/unexpected/IMPORTS File:pkg/views.py -> File:pkg/__init__.py`
- `case/py-receptor-atribuicao/missing/CALLS Function:billing.py:invoice_total@4 -> Method:models.py:total@2`
- `case/py-receptor-atribuicao/missing/CALLS Function:billing.py:receipt_total@9 -> Method:models.py:total@7`
- `case/py-tipo-anotado/missing/CALLS Function:service.py:lookup@4 -> Method:repo.py:find@2`
- `case/rs-caminho-qualificado/missing/CALLS Function:src/lib.rs:total@3 -> Function:src/math.rs:add@1`
- `case/rs-chamada-local/missing/CALLS Function:src/lib.rs:count_twice@24 -> Method:src/lib.rs:bump@10`
- `case/rs-homonimo-modulos/missing/CALLS Function:src/lib.rs:run@6 -> Function:src/fast.rs:compute@1`
- `case/rs-homonimo-modulos/missing/IMPORTS File:src/lib.rs -> File:src/fast.rs`
- `case/rs-ponteiro-funcao/limitation-signal`
- `case/rs-pub-use-reexport/missing/IMPORTS File:src/app.rs -> File:src/lib.rs`
- `case/rs-pub-use-reexport/missing/IMPORTS File:src/bin/tool.rs -> File:src/lib.rs`
- `case/rs-pub-use-reexport/missing/IMPORTS File:src/lib.rs -> File:src/inner.rs`
- `case/rs-use-entre-modulos/missing/IMPORTS File:src/lib.rs -> File:src/text.rs`
- `case/rs-use-entre-modulos/missing/IMPORTS File:src/lib.rs -> File:src/util.rs`
- `case/ts-acesso-dinamico/limitation-signal`
- `case/ts-alias-tsconfig/unexpected/CALLS Function:src/core/clock.ts:now@1 -> Function:src/core/clock.ts:now@1`
- `case/ts-chamada-local/missing/CALLS Function:cart.ts:checkout@21 -> Method:cart.ts:add@8`
- `case/ts-chamada-local/missing/CALLS Function:cart.ts:checkout@21 -> Method:cart.ts:total@12`
- `case/ts-chamada-local/unexpected/CALLS Function:cart.ts:round@1 -> Function:cart.ts:round@1`
- `case/ts-classe-abstrata/missing/EXTENDS Class:job.ts:Backup@9 -> Class:job.ts:Job@1`
- `case/ts-import-nomeado-alias-namespace/missing/CALLS Function:calc.ts:compute@4 -> Function:math.ts:neg@9`
- `case/ts-sombreamento-local/unexpected/CALLS Function:log.ts:log@1 -> Function:log.ts:log@1`
- `case/tsx-componente-dinamico/limitation-signal`
- `case/tsx-jsx-aninhado-default/missing/CALLS Function:Page.tsx:Page@4 -> Function:Card.tsx:Card@1`
- `sample/ce-caminho-qualificado-context/missing/CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/mcp/src/cli_bridge.rs:context@37`
- `sample/ce-caminho-qualificado-crate/missing/CALLS Function:crates/mcp/src/cli_bridge.rs:context@37 -> Function:crates/mcp/src/tools/context.rs:run@99`
- `sample/ce-caminho-qualificado-cypher/missing/CALLS Function:crates/cli/src/main.rs:run@690 -> Function:crates/mcp/src/cli_bridge.rs:cypher@75`
- `sample/ce-funcao-associada-importada/missing/CALLS Function:crates/mcp/src/cli_bridge.rs:run_sync@22 -> Method:crates/mcp/src/repos.rs:new@152`
- `sample/ce-import-crate/missing/IMPORTS File:crates/cli/src/main.rs -> File:crates/store/src/lib.rs`
- `sample/ce-pub-use/missing/IMPORTS File:crates/store/src/lib.rs -> File:crates/store/src/registry.rs`
- `sample/ce-use-modulo/missing/IMPORTS File:crates/mcp/src/cli_bridge.rs -> File:crates/mcp/src/repos.rs`
- `sample/gn-heranca-abstrata/missing/EXTENDS Class:gitnexus/src/core/ingestion/cfg/visitors/go-harvest.ts:GoHarvester@98 -> Class:gitnexus/src/core/ingestion/cfg/visitors/scope-tree-harvest.ts:ScopeTreeHarvester@55`
- `search/conceituais/c01/miss`
- `search/conceituais/c02/miss`
- `search/conceituais/c03/miss`
- `search/conceituais/c04/miss`
- `search/conceituais/c05/miss`
- `search/conceituais/c10/miss`
- `search/sp5-aceitas/sp5-01/miss`
- `search/sp5-aceitas/sp5-05/miss`
- `search/sp5-aceitas/sp5-06/miss`
- `search/sp5-aceitas/sp5-07/miss`
- `search/sp5-aceitas/sp5-09/miss`
- `search/sp5-aceitas/sp5-10/miss`
