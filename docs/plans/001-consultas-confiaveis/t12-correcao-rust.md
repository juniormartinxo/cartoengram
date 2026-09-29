# T12: Qualificar relações Rust contra o corpus

Publicado em [#13](https://github.com/juniormartinxo/cartoengram/issues/13) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US33, US34. Aceites relacionados: A13. Decisões: Testing: Corpus e correção.

## What to build

Qualificar a parte Rust do corpus e as referências anotadas do próprio Cartoengram. Corrigir apenas discrepâncias demonstradas e limitar o suporte ao que foi declarado antes da medição.

## Acceptance criteria

- [ ] Executar os quatro ou mais positivos e dois ou mais negativos/ambíguos Rust congelados, cobrindo escopo, imports/módulos suportados e relações locais/entre arquivos.
- [ ] Exigir FP=0 e FN=0 nos casos determinísticos suportados e nos vínculos obrigatórios das amostras reais Rust. Casos inconclusivos não inventam relações e explicam a limitação.
- [ ] Observar ingestão, persistência e contexto/impacto por CLI/MCP reais. Demonstrar como a referência de código justifica cada divergência corrigida.
- [ ] Publicar precisão/recall por construção quando houver denominador e distinguir identidade/granularidade de relação perdida. Ausência de amostra permanece explícita.
- [ ] Não atualizar expectativas a partir do novo resultado nem reclassificar positivos. Ativar o conjunto Rust como portão; correções compartilhadas preservam os casos já aceitos das demais linguagens.

## Blocked by

- [#9](https://github.com/juniormartinxo/cartoengram/issues/9) — Explicar resultados parciais e limites do impacto
