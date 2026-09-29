# T14: Qualificar TSX e a atribuição de usos JSX

Publicado em [#15](https://github.com/juniormartinxo/cartoengram/issues/15) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US33, US34. Aceites relacionados: A13. Decisões: Testing: Corpus e correção.

## What to build

Qualificar os usos e relações TSX, sobretudo quem consome um componente JSX. A evidência vem do corpus e das amostras reais, preservando as distinções de identidade do Cartoengram.

## Acceptance criteria

- [ ] Executar os quatro ou mais positivos e dois ou mais negativos/ambíguos TSX congelados, incluindo import, componente homônimo/escopo e JSX local e entre arquivos.
- [ ] Declarar e verificar a atribuição do símbolo consumidor nos casos JSX; comparar relações e locais, sem exigir identidade textual igual à do GitNexus.
- [ ] Exigir FP=0 e FN=0 nos suportados e nos usos JSX obrigatórios anotados de código real. Construções inconclusivas explicam limites, sem relações fabricadas.
- [ ] Exercitar ingestão, persistência e contexto/impacto por CLI/MCP reais; corrigir somente divergências demonstradas e preservar casos JS/TS aceitos quando tocar mecanismos compartilhados.
- [ ] Publicar métricas com denominadores e ativar o conjunto TSX como portão, sem regenerar expectativas ou reclassificar positivos. Esta tarefa não é bloqueada artificialmente por [#14](https://github.com/juniormartinxo/cartoengram/issues/14); falhas compartilhadas comprovadas devem ser coordenadas sem duplicar correções.

## Blocked by

- [#9](https://github.com/juniormartinxo/cartoengram/issues/9) — Explicar resultados parciais e limites do impacto
