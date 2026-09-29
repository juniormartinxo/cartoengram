# T15: Qualificar a relevância da busca nas duas interfaces

Publicado em [#16](https://github.com/juniormartinxo/cartoengram/issues/16) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US29, US30, US31, US34. Aceites relacionados: A15, A17. Decisões: 6: ranking; 7; Testing: Corpus e correção.

## What to build

Executar o corpus de busca congelado no fluxo real CLI/MCP e ajustar apenas regressões ou insuficiências demonstradas, preservando o modo de busca declarado e a transparência da degradação.

## Acceptance criteria

- [ ] Preservar os casos de busca já aceitos e executar as dez consultas conceituais com seus conjuntos relevantes congelados em [#2](https://github.com/juniormartinxo/cartoengram/issues/2).
- [ ] Obter resultado relevante no top 5 para pelo menos nove consultas; publicar a lista completa, o modo lexical/semântico, opções, corpus e versões. Não escolher expectativas ou modo a posteriori para ocultar falha.
- [ ] CLI e MCP com os mesmos argumentos retornam ranking/agrupamento e interpretação equivalentes. Diferentes modos de busca não são comparados como se fossem equivalentes.
- [ ] Comparar GitNexus no mesmo código e explicar divergências por relevância; não exigir ordenação idêntica entre alternativas válidas.
- [ ] Exercitar ausência de embeddings e degradação visível de [#11](https://github.com/juniormartinxo/cartoengram/issues/11); não usar vetores incompatíveis para atingir a meta.
- [ ] Ativar os casos como portão de regressão com banco e processos reais, sem API de LLM para julgar relevância no teste.

## Blocked by

- [#2](https://github.com/juniormartinxo/cartoengram/issues/2) — Congelar o corpus de correção e relevância
- [#11](https://github.com/juniormartinxo/cartoengram/issues/11) — Preservar opções e explicitar degradação semântica
