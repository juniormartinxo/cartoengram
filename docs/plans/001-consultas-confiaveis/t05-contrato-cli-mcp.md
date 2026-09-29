# T05: Unificar as respostas e a busca de CLI e MCP

Publicado em [#6](https://github.com/juniormartinxo/cartoengram/issues/6) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US24, US26, US27, US31, US32. Aceites relacionados: A13, A15. Decisões: 1; 6.

## What to build

Expor o contrato versionado comum nas consultas de código e compartilhar sua execução entre CLI e MCP. Tornar verificável a equivalência de resultados sem prometer abrangência que ainda não foi comprovada.

## Acceptance criteria

- [ ] Adotar schema_version=1 e os estados ready/indexing/failed. Para os fluxos disponíveis nesta tarefa, ready identifica repositório/requisição, analysis, freshness, coverage e data; failed informa código estável, mensagem, ação e possibilidade de repetição. [#7](https://github.com/juniormartinxo/cartoengram/issues/7) ativa o fluxo indexing.
- [ ] Identificar version_id, data de indexação e HEAD opcional. Freshness distingue current/changed/unknown com razões e momento da observação; abrangência sem recibos é unknown, inclusive no legado.
- [ ] Manter ausência/ambiguidade de símbolo como resultado de domínio em data. Separar resultado parcial de falha operacional; não usar listas vazias como representação de erro ou preparação.
- [ ] Usar o mesmo ranking, parâmetros e agrupamento em query CLI/MCP. Aplicar o contrato às demais consultas de código, preservando a interpretação dos modos humanos e os nomes das ferramentas.
- [ ] CLI retorna 0 para ready, 1 para failed e 2 para argumentos inválidos; reservar/documentar 3 para indexing, validado em [#7](https://github.com/juniormartinxo/cartoengram/issues/7). MCP indica erro somente para failed; stdout contém exclusivamente o protocolo.
- [ ] Retirar certezas indevidas de impact: zero dependentes ou evidência insuficiente produz UNKNOWN, preservando contagens conhecidas e sem afirmar que dependência direta necessariamente quebra. [#9](https://github.com/juniormartinxo/cartoengram/issues/9) adiciona os recibos e a atribuição detalhada dos limites.
- [ ] Estender a fronteira existente de testes de processos CLI/MCP com índice real para comparar envelopes, resultados, erros, busca, help e códigos de saída. Não duplicar regras de seleção/análise nos adaptadores.

## Blocked by

- [#5](https://github.com/juniormartinxo/cartoengram/issues/5) — Publicar gerações sem interromper leitores
