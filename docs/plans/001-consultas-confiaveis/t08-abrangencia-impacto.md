# T08: Explicar resultados parciais e limites do impacto

Publicado em [#9](https://github.com/juniormartinxo/cartoengram/issues/9) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US26, US27, US32, US33. Aceites relacionados: A13, A15. Decisões: 3: recibos; 6: abrangência.

## What to build

Transportar evidências de inclusão, omissão e resolução da indexação até as respostas. Permitir ao agente reconhecer quando a análise é parcial ou desconhecida, inclusive quando a consulta retorna vazia.

## Acceptance criteria

- [ ] Persistir recibos positivos e limitações por geração: insumos incluídos, falhas de parsing, omissões, resolução inconclusiva e escopo de linguagens/construções.
- [ ] Calcular qualified/partial/unknown relativo ao escopo declarado, exigindo evidência positiva para qualified. Ausência de recibo é unknown; contadores gerais não viram confiança estatística nem garantia sobre comportamento dinâmico.
- [ ] Atribuir limitações ao resultado quando houver evidência; limitações localizáveis somente no índice são explicitamente globais. Paginação e corte de travessia aparecem na resposta, inclusive vazia.
- [ ] Em impact, separar dependências encontradas da avaliação. Zero ou abrangência/defasagem insuficientemente conhecida produz UNKNOWN; preservar contagens e indicar limite inferior quando cabível.
- [ ] Usar os casos congelados de resolução inconclusiva/dinâmica para comprovar limites e ausência de relações fabricadas nas respostas. Não alterar expectativas nem usar esta tarefa para corrigir toda a semântica dos resolvedores.
- [ ] Verificar CLI/MCP reais, persistência/reabertura, índice legado, omissão, erro de parsing e travessia truncada. Resultado parcial continua ready, distinto de falha operacional.

## Blocked by

- [#2](https://github.com/juniormartinxo/cartoengram/issues/2) — Congelar o corpus de correção e relevância
- [#6](https://github.com/juniormartinxo/cartoengram/issues/6) — Unificar as respostas e a busca de CLI e MCP
