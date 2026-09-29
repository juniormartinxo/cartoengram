---
status: accepted
date: 2026-09-25
---

# Evoluir como sucessor independente com foco em confiabilidade

Reafirmamos o posicionamento da [spec 001](../specs/001-spec-v1.md): Cartoengram é um sucessor independente do GitNexus, com equivalência a demonstrar nas tarefas essenciais dos agentes. A prioridade acordada é a confiabilidade de busca, contexto e análise de impacto; reproduzir toda a superfície do GitNexus ou garantir substituição sem adaptação de clientes não é o critério de sucesso. O código próprio continua em Rust, com dependências nativas admitidas, preservando a possibilidade de usar LadybugDB e tree-sitter sem reimplementar toda a cadeia.

## Consequências

- Compatibilidade deve ser definida por tarefa e contrato; nomes iguais de ferramentas não demonstram equivalência de resultados.
- Divergências em relação ao GitNexus podem ser deliberadas e devem ser justificadas, inclusive quando a referência omitir uma relação correta.
- A inclusão das integrações com agentes e a sequência de expansão para análise entre repositórios estão no [ADR 0002](0002-incluir-integracoes-e-analise-entre-repositorios.md). O comportamento das consultas está no [ADR 0003](0003-atualizar-sob-demanda-e-explicitar-limites.md), e a política de qualificação, no [ADR 0004](0004-qualificar-pelo-codigo-e-pelo-uso-real.md).

Decisão confirmada na rodada Q1–Q3 de `grill-with-docs`, em 2026-09-25. As rodadas seguintes estão consolidadas no [mapa de decisões](README.md).
