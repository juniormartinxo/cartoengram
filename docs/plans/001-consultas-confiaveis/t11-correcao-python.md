# T11: Qualificar relações Python contra o corpus

Publicado em [#12](https://github.com/juniormartinxo/cartoengram/issues/12) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US33, US34. Aceites relacionados: A13. Decisões: Testing: Corpus e correção.

## What to build

Executar e qualificar a parte Python do corpus congelado, corrigindo somente as discrepâncias demonstradas. Se a base já atender às expectativas, entregar a evidência e o portão de regressão sem reescrever o resolvedor.

## Acceptance criteria

- [ ] Executar os quatro ou mais positivos e dois ou mais negativos/ambíguos Python congelados, incluindo escopo/homônimos, imports, chamadas entre arquivos e herança quando aplicável.
- [ ] Comparar os conjuntos de relações esperadas e obtidas: FP=0 e FN=0 nos suportados. Casos inconclusivos apresentam limitações corretas e nenhuma relação fabricada.
- [ ] Percorrer ingestão, persistência e contexto/impacto em CLI/MCP reais; não limitar o aceite a funções isoladas do resolvedor.
- [ ] Julgar diferenças de identidade/granularidade e do GitNexus pelo código. Incluir as amostras reais Python, se existentes no corpus, e publicar denominadores/ausência de amostra.
- [ ] Congelar expectativas antes das correções; não reclassificar positivos para contornar falhas. Ativar o conjunto Python como portão de regressão e preservar casos aceitos das outras linguagens quando tocar resolução compartilhada.

## Blocked by

- [#9](https://github.com/juniormartinxo/cartoengram/issues/9) — Explicar resultados parciais e limites do impacto
