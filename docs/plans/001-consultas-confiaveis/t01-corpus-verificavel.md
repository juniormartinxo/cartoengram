# T01: Congelar o corpus de correção e relevância

Publicado em [#2](https://github.com/juniormartinxo/cartoengram/issues/2) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US33, US34, US36. Qualificação: corpus e correção, com critérios quantitativos da spec. Decisões: Testing: Corpus e correção.

## What to build

Permitir ao mantenedor medir o que o Cartoengram encontra, perde ou inventa antes de alterar os resolvedores. Entregar casos, expectativas justificadas no código e um executor de comparação; o GitNexus é comparador, não gerador das respostas esperadas.

## Acceptance criteria

- [ ] Congelar ao menos quatro casos positivos determinísticos e dois negativos/ambíguos para cada linguagem: Python, TypeScript, TSX, JavaScript e Rust. Declarar construções suportadas e limites, cobrindo escopo/homônimos, relações locais/entre arquivos, imports, herança quando aplicável e consumidor JSX.
- [ ] Anotar pelo menos vinte locais de referência de código real de Cartoengram e GitNexus, com commits fixados, incluindo import/re-export, chamada entre arquivos e JSX. Cada expectativa aponta símbolos/locais e explica a relação.
- [ ] Preservar os casos de busca aceitos e congelar dez consultas conceituais com conjuntos relevantes antes de medir o ranking; declarar o modo lexical/semântico escolhido.
- [ ] Executar a linha de base com o indexador/banco reais e publicar FP/FN, precisão/recall por linguagem/construção quando houver denominador, diferenças de granularidade e ausência de amostra. Não extrapolar as amostras para qualidade global.
- [ ] Registrar divergências como falhas conhecidas, sem regenerar expectativas a partir da implementação, reclassificar positivos ou transformar skip em aprovação. A preparação do corpus pode terminar com discrepâncias abertas; a qualificação correspondente permanece nas tarefas [#12](https://github.com/juniormartinxo/cartoengram/issues/12), [#13](https://github.com/juniormartinxo/cartoengram/issues/13), [#14](https://github.com/juniormartinxo/cartoengram/issues/14), [#15](https://github.com/juniormartinxo/cartoengram/issues/15), [#16](https://github.com/juniormartinxo/cartoengram/issues/16).
- [ ] Documentar um comando reproduzível, versões e insumos. Nenhuma correção do resolvedor é necessária para concluir esta preparação; as expectativas ficam congeladas antes dessas correções.

## Blocked by

Nenhuma; pode começar imediatamente.
