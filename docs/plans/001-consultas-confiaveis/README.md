# Plano publicado da spec #1

Status: **divisão aprovada e 19 tarefas publicadas** em 2026-09-25 como sub-issues da [spec #1](https://github.com/juniormartinxo/cartoengram/issues/1), com a label `ready-for-agent`. Os tickets são #2–#20 e têm 26 dependências nativas. Corpos, títulos, labels, sub-issues e bloqueios foram relidos e comparados com a divisão aprovada.

O tracker é o GitHub. T01–T19 preservam a identificação usada na proposta; a coluna Issue aponta para cada tarefa publicada. Os arquivos locais registram os corpos publicados, sem substituir o estado atual das issues. Corpo, título, estado, labels e comentários da spec-pai foram preservados. Implementação e validação funcional permanecem pendentes.

## Entregas e bloqueios

Cada tarefa descreve comportamento verificável, critérios e bloqueios diretos. As dependências são de comportamento/artefato necessário; trabalhar no mesmo arquivo não cria, sozinho, um bloqueio. A primeira extração do coordenador acontece junto da seleção de repositório em T02; não há uma refatoração horizontal isolada.

| Tarefa | Issue | Bloqueada por | Entrega verificável |
|---|---|---|---|
| [T01: Congelar o corpus de correção e relevância](t01-corpus-verificavel.md) | [#2](https://github.com/juniormartinxo/cartoengram/issues/2) | Nenhuma | Corpus com respostas justificadas pelo código e uma linha de base reproduzível. |
| [T02: Selecionar e isolar repositórios e worktrees](t02-identidade-repositorios.md) | [#3](https://github.com/juniormartinxo/cartoengram/issues/3) | Nenhuma | CLI e MCP selecionam o mesmo checkout sem confundir nomes iguais. |
| [T03: Indexar uma captura coerente do código](t03-captura-coerente.md) | [#4](https://github.com/juniormartinxo/cartoengram/issues/4) | T02 | Uma análise manual usa os mesmos conteúdos em todas as etapas e identifica a versão analisada. |
| [T04: Publicar gerações sem interromper leitores](t04-publicacao-geracoes.md) | [#5](https://github.com/juniormartinxo/cartoengram/issues/5) | T03 | Uma nova geração entra em uso inteira; leitores em andamento concluem na anterior. |
| [T05: Unificar as respostas e a busca de CLI e MCP](t05-contrato-cli-mcp.md) | [#6](https://github.com/juniormartinxo/cartoengram/issues/6) | T04 | As duas interfaces dão o mesmo resultado e distinguem dados, limitações e falhas. |
| [T06: Atualizar sob demanda com espera e retomada](t06-indexacao-sob-demanda.md) | [#7](https://github.com/juniormartinxo/cartoengram/issues/7) | T05 | A consulta cria ou atualiza o índice, devolve andamento ao esgotar a espera e pode ser retomada. |
| [T07: Recuperar falhas e conservar a continuidade](t07-recuperacao-continuidade.md) | [#8](https://github.com/juniormartinxo/cartoengram/issues/8) | T06 | Falhas têm ação clara; tokens não mudam de versão e índice antigo exige escolha explícita. |
| [T08: Explicar resultados parciais e limites do impacto](t08-abrangencia-impacto.md) | [#9](https://github.com/juniormartinxo/cartoengram/issues/9) | T01, T05 | Cada consulta distingue relações encontradas de evidência suficiente para avaliar impacto. |
| [T09: Alinhar conteúdo e alterações à versão analisada](t09-conteudo-diff-versionados.md) | [#10](https://github.com/juniormartinxo/cartoengram/issues/10) | T05 | Conteúdo, contexto e detect_changes descrevem a mesma versão do código. |
| [T10: Preservar opções e explicitar degradação semântica](t10-politica-embeddings.md) | [#11](https://github.com/juniormartinxo/cartoengram/issues/11) | T07 | Busca lexical funciona sem download; vetores acompanham conteúdo e configuração. |
| [T11: Qualificar relações Python contra o corpus](t11-correcao-python.md) | [#12](https://github.com/juniormartinxo/cartoengram/issues/12) | T08 | Relações Python e suas limitações são verificadas ponta a ponta. |
| [T12: Qualificar relações Rust contra o corpus](t12-correcao-rust.md) | [#13](https://github.com/juniormartinxo/cartoengram/issues/13) | T08 | Relações Rust, inclusive amostras do Cartoengram, têm expectativas verificadas. |
| [T13: Qualificar relações JavaScript e TypeScript](t13-correcao-javascript-typescript.md) | [#14](https://github.com/juniormartinxo/cartoengram/issues/14) | T08 | Imports, re-exports e chamadas JS/TS têm evidência de correção. |
| [T14: Qualificar TSX e a atribuição de usos JSX](t14-correcao-tsx.md) | [#15](https://github.com/juniormartinxo/cartoengram/issues/15) | T08 | Usos JSX apontam o consumidor correto, com limites explícitos. |
| [T15: Qualificar a relevância da busca nas duas interfaces](t15-relevancia-busca.md) | [#16](https://github.com/juniormartinxo/cartoengram/issues/16) | T01, T10 | A busca mantém os casos aceitos e encontra resultado relevante em pelo menos 9 de 10 consultas. |
| [T16: Instalar, diagnosticar e remover a integração Claude Code](t16-integracao-claude.md) | [#17](https://github.com/juniormartinxo/cartoengram/issues/17) | T07, T09 | Claude Code recebe MCP e skill com setup seguro, diagnóstico e remoção seletiva. |
| [T17: Integrar Codex e reconciliar os dois clientes](t17-integracao-codex.md) | [#18](https://github.com/juniormartinxo/cartoengram/issues/18) | T16 | Codex recebe o mesmo fluxo; a opção all trata falhas por cliente e preserva configurações. |
| [T18: Medir desempenho e estabilidade com escopo comparável](t18-desempenho-estabilidade.md) | [#19](https://github.com/juniormartinxo/cartoengram/issues/19) | T09, T11, T12, T13, T14, T15 | Relatório reproduzível mede toda a operação, qualidade e recuperação sem selecionar a melhor rodada. |
| [T19: Qualificar a entrega e o uso real em Claude Code e Codex](t19-qualificacao-final.md) | [#20](https://github.com/juniormartinxo/cartoengram/issues/20) | T17, T18 | Evidência da versão final cobre todos os aceites, metas e sessões reais dos dois clientes. |

T01 e T02 formam a fronteira inicial. Recomenda-se iniciar por T01 para fixar a régua de correção; T02 independe dela. T03–T07 entregam o fluxo de preparação de modo incremental, com demonstrações pelo produto em cada passo. Não é necessário iniciar todas as frentes simultaneamente.

T11–T14 distribuem a qualificação dos resolvedores em tarefas delimitadas. JavaScript e TypeScript ficam juntas por compartilharem construções; TSX tem seu próprio aceite de atribuição JSX. Essas tarefas partem do corpus congelado e não presumem bugs já confirmados: corrigem somente discrepâncias demonstradas e ativam os respectivos portões. T13 e T14 podem avançar independentemente, coordenando eventuais correções compartilhadas.

T16 entrega um fluxo completo para Claude Code, inclusive gerenciamento de instalação/recibos. T17 reutiliza esse comportamento para Codex e conclui `--client all`; esse reaproveitamento justifica a dependência. A18 permanece em T19 até haver sessões reais de ambos os clientes.

T18 entrega o protocolo, medidas e veredito de desempenho/estabilidade. Pode concluir o relatório com metas falhas explicitadas, mas isso **impede concluir T19 e qualificar a entrega**. Correções descobertas pela medição precisam de escopo verificável; não se promete uma otimização ilimitada dentro do ticket de medição.

## Cobertura dos aceites

A matriz distingue quem implementa/demonstra cada comportamento da conferência final integrada. Casos compartilhados indicam partes complementares; T19 precisa comprovar o cenário completo na versão final. O plano cobre requisitos, não representa testes já executados.

| Aceite | Cenário | Tarefas responsáveis antes da conferência final |
|---|---|---|
| A01 | Primeira consulta sem índice | T06 |
| A02 | Consulta sem mudanças | T06 |
| A03 | Edições sem commit, adição/exclusão/renomeação | T03, T06 |
| A04 | Configuração e conteúdo com tamanho/mtime preservados | T03, T06 |
| A05 | Espera padrão e zero espera | T06, T18 |
| A06 | Processos simultâneos e analyze manual | T06, T18 |
| A07 | Saída do iniciador e morte do trabalhador | T06, T07, T18 |
| A08 | Edições durante captura/construção | T03, T06 |
| A09 | Publicação interrompida e recuperação | T04, T07, T18 |
| A10 | Índice anterior somente por escolha explícita | T07 |
| A11 | Retomada, tokens inválidos e expiração | T06, T07 |
| A12 | Homônimos/worktrees e isolamento | T02, T04, T06, T07 |
| A13 | Limitações, dinâmica e travessia truncada | T05, T08, T11, T12, T13, T14 |
| A14 | Conteúdo/diff alinhados e ausência de símbolo | T09 |
| A15 | Equivalência CLI/MCP e códigos | T05, T06, T08, T09, T15 |
| A16 | Setup/doctor/uninstall e preservação | T16, T17 |
| A17 | Embeddings e degradação visível | T10, T15 |
| A18 | Uso real dos dois clientes | T19 — sessão real |

T19 confere A01–A18. Além dessa matriz, T01/T11–T15 cobrem o corpus e a qualidade de busca; T18 mede O1/O3 e stress; T19 exige todos os portões satisfeitos. Pelo menos trinta cenários de linguagem, vinte referências reais e dez consultas conceituais são mínimos da spec, não amostras a escolher depois de observar resultados.

## Cobertura das histórias

US01–US38 correspondem à numeração de User Stories da spec. Os tickets listam suas histórias diretamente; abaixo está o mapa agrupado para leitura.

| Histórias | Tarefas | Responsabilidade |
|---|---|---|
| US01–US02 | T16, T17, T19 | Integração e uso real de Claude Code/Codex |
| US03–US08 | T16, T17 | Seleção de cliente, repetição, conflitos, diagnóstico, remoção e skills |
| US09–US10, US37 | T02; isolamento de continuidade em T06–T07 | Identidade, seleção, worktrees e preparação para expansão futura |
| US11–US19 | T03, T06, T07 | Primeiro índice, mudanças, espera, continuidade e concorrência |
| US20–US22 | T03, T04, T06, T09 | Captura, versão analisada, edição concorrente e defasagem |
| US23–US25 | T04, T05, T07 | Preservação, falha acionável e escolha explícita do índice anterior |
| US26–US28 | T05, T08, T09 | Resultado parcial, impacto, conteúdo e alterações |
| US29–US30 | T10, T15 | Política de embeddings e relevância |
| US31–US32 | T05–T09, T15, T18, T19 | Contratos e processos reais |
| US33–US34 | T01, T08, T11–T15 | Corpus, correção, julgamento de divergências e busca |
| US35, US38 | T16, T17, T19 | Linux x86_64 e qualificação dos clientes |
| US36 | T01, T18, T19 | Qualidade e desempenho comparáveis |

## Limites e validação do plano

Continuam válidos o [glossário](../../../CONTEXT.md), os [ADRs](../../adr/README.md) e todos os critérios da spec. Esta etapa permanece em análise individual por repositório, com Claude Code/Codex, MCP/skills e Linux x86_64. A identidade necessária à expansão futura está em T02; a análise entre repositórios e hooks não foram adicionados ao escopo.

A qualificação usa processos CLI/MCP e banco reais. As sessões dos clientes são evidência separada; ausência de credencial/acesso, dependência ou oráculo permanece pendente. Não executar código do projeto analisado para indexá-lo. Não há publicação de release ou fechamento automático da spec-pai.

Verificações estruturais do plano publicado: 19 tarefas, 121 critérios, 38 histórias e 18 aceites representados; grafo sem ciclos, sem bloqueios diretos redundantes e com todas as tarefas alcançando T19; referências locais verificadas. A releitura confirmou 19 sub-issues e 26 dependências nativas. O [registro da publicação](publication.json) contém o mapa de IDs e as verificações. Isso não é validação funcional da implementação.

## Publicação e início da execução

A divisão e os bloqueios foram aprovados pelo usuário na sessão de 2026-09-25 e publicados pelo fluxo da [skill to-tickets](../../../.agents/skills/to-tickets/SKILL.md).

As tarefas sem bloqueios verificadas são [#2 — corpus](https://github.com/juniormartinxo/cartoengram/issues/2) e [#3 — identidade dos repositórios](https://github.com/juniormartinxo/cartoengram/issues/3), abertas e atribuídas a Junior Martins no GitHub. A publicação preservou as atribuições encontradas na releitura. Recomenda-se começar por #2 para congelar os critérios antes das mudanças dos resolvedores. As demais tarefas ficam condicionadas aos bloqueios nativos.

A implementação e os aceites funcionais permanecem pendentes. Esta etapa não criou commit ou release.
