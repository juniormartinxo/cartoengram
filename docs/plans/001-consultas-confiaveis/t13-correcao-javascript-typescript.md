# T13: Qualificar relações JavaScript e TypeScript

Publicado em [#14](https://github.com/juniormartinxo/cartoengram/issues/14) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US33, US34. Aceites relacionados: A13. Decisões: Testing: Corpus e correção.

## What to build

Qualificar as relações compartilhadas do domínio JavaScript/TypeScript com resultados separados por linguagem. A atribuição do consumidor JSX fica em [#15](https://github.com/juniormartinxo/cartoengram/issues/15).

## Acceptance criteria

- [ ] Executar pelo menos quatro positivos e dois negativos/ambíguos de cada uma das duas linguagens, conforme corpus congelado: escopo, nomes iguais, imports/re-exports suportados, chamadas entre arquivos e herança quando aplicável.
- [ ] Exigir conjuntos exatos, FP=0 e FN=0, nos suportados e nos vínculos obrigatórios das amostras reais JS/TS, incluindo as referências anotadas do GitNexus.
- [ ] Para construções sem suporte ou ambíguas, expor a limitação e não fabricar vínculo. Reconhecer extensão de arquivo não é evidência de suporte semântico completo.
- [ ] Qualificar a cadeia ingestão/banco/contexto/impacto pela CLI e MCP reais; corrigir apenas falhas demonstradas pelo corpus, sem ampliar indiscriminadamente a linguagem.
- [ ] Publicar contagens/precisão/recall por linguagem e construção, julgando divergências com GitNexus pelo código. Manter expectativas congeladas e ativar os dois conjuntos como portões de regressão.

## Blocked by

- [#9](https://github.com/juniormartinxo/cartoengram/issues/9) — Explicar resultados parciais e limites do impacto
