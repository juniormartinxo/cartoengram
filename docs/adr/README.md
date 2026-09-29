# Desenho do Cartoengram

Consolidação da sessão `grill-with-docs` de 2026-09-25. As decisões Q1–Q16 foram aprovadas pelo usuário; os documentos registram o produto pretendido e não declaram as capacidades novas implementadas ou validadas.

A [especificação técnica foi publicada na issue #1](https://github.com/juniormartinxo/cartoengram/issues/1), com a label `ready-for-agent`, 38 histórias de usuário e 18 cenários obrigatórios de aceite. O corpo publicado foi relido e comparado com o documento preparado.

## Árvore de decisões

| Ramo | Decisões aprovadas | Registro |
|---|---|---|
| Posicionamento — Q1–Q3 | Sucessor independente; prioridade de confiabilidade; código próprio em Rust com dependências nativas admitidas | [ADR 0001](0001-sucessor-independente-com-foco-em-confiabilidade.md) |
| Entrega inicial — Q4–Q6, Q13–Q14 | Claude Code e Codex via MCP e skills; `setup`, `doctor`, `uninstall`; Linux x86_64; análise individual por repositório | [ADR 0002](0002-incluir-integracoes-e-analise-entre-repositorios.md) |
| Consulta e atualização — Q7, Q9–Q12, Q16 | Criação e atualização automáticas sob demanda; alterações sem commit; espera configurável de 5 s; continuidade; atualização compartilhada; versão analisada coerente; falha acionável; índice anterior apenas por escolha explícita | [ADR 0003](0003-atualizar-sob-demanda-e-explicitar-limites.md) |
| Confiança e qualificação — Q8, Q14–Q16 | Limites explícitos em resultados parciais; corpus verificado no código; falsos positivos e negativos; uso real nos dois clientes; metas de desempenho com nova medição comparável | [ADR 0004](0004-qualificar-pelo-codigo-e-pelo-uso-real.md) |
| Expansão — Q5–Q6 | Análise entre repositórios prevista na arquitetura; hooks posteriores à validação do fluxo inicial | [ADR 0002](0002-incluir-integracoes-e-analise-entre-repositorios.md) |

O [glossário](../../CONTEXT.md) distingue índice, versão analisada, defasagem e resultado parcial. A [spec 001](../specs/001-spec-v1.md) é a base histórica; as decisões desta sessão prevalecem nos pontos explicitamente revisados. As cinco linguagens e os demais limites originais não foram ampliados nesta sessão.

## O que a leitura do código mostrou

- Já existem implementação Rust, CLI, MCP, busca híbrida e testes de protocolo; a entrega parte dessa base.
- A verificação atual de defasagem compara commits e não identifica todas as edições não commitadas.
- A indexação atual reconstrói o grafo e relê arquivos em diferentes fases. Coordenação de atualizações, coerência da versão analisada e publicação que preserve o último índice válido exigem trabalho.
- A resposta atual de impacto deriva risco da contagem de dependentes; os limites da análise precisam chegar às respostas.
- A instalação e o uso nos aplicativos Claude Code e Codex precisam de qualificação própria; testes de protocolo e relatórios antigos não bastam.

Essas observações vêm de leitura estática nesta sessão, não de uma nova execução dos testes ou benchmarks. Referências: [defasagem](../../crates/mcp/src/staleness.rs), [persistência](../../crates/store/src/lbug_store.rs), [coordenação de leitores](../../crates/mcp/src/repos.rs), [impacto](../../crates/mcp/src/tools/impact.rs), [teste de protocolo](../../crates/cli/tests/mcp_cli.rs) e [aceitação histórica MCP](../archive/specs/2026-07-10-sp4-aceitacao.md).

## Especificação técnica e trabalho posterior

A issue #1 define os contratos de resposta e continuidade, identidade e versão analisada, coordenação entre processos, publicação por gerações, política de corpus, metas e procedimentos de instalação/qualificação. A preparação dos casos concretos do corpus precede as alterações correspondentes do resolvedor. O [plano aprovado e publicado](../plans/001-consultas-confiaveis/README.md) contém 19 tarefas (#2–#20), com critérios de aceite, vínculos de sub-issue à spec e 26 dependências nativas verificadas.

Especificações e tickets seguem o [tracker do projeto](../agents/issue-tracker.md). A especificação e as 19 tarefas foram publicadas e relidas. As primeiras tarefas sem bloqueios são [#2 — corpus](https://github.com/juniormartinxo/cartoengram/issues/2) e [#3 — identidade](https://github.com/juniormartinxo/cartoengram/issues/3). A implementação e os aceites funcionais permanecem pendentes.
