# T09: Alinhar conteúdo e alterações à versão analisada

Publicado em [#10](https://github.com/juniormartinxo/cartoengram/issues/10) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US20, US22, US28. Aceites relacionados: A14, A15. Decisões: 3: conteúdo e diff; 6: recursos.

## What to build

Concluir a leitura de conteúdo e análise de alterações sobre a geração fixada pela consulta, incluindo recursos MCP. Uma edição posterior não pode combinar diff novo com símbolos antigos.

## Acceptance criteria

- [ ] include_content lê somente o conteúdo imutável da geração; contexto, impacto e recursos que leem o índice identificam e mantêm a geração durante toda a operação.
- [ ] Materializar o diff e resolver as referências Git em alinhamento com a versão analisada. Referências resolvidas e escopo do diff fazem parte da identidade da consulta e, ao integrar [#7](https://github.com/juniormartinxo/cartoengram/issues/7), da continuidade.
- [ ] Retornar VERSION_MISMATCH com ação de repetir quando não for possível manter o alinhamento, inclusive quando o checkout ou referência Git mudar no meio da operação.
- [ ] Recursos de conteúdo que precisam de preparação dão orientação estruturada para a consulta correspondente; recursos de esquema/listagem continuam leves. Não servir conteúdo sem identificação de versão.
- [ ] Preservar ausência/ambiguidade de símbolo como domínio em data, com versão e abrangência. Defasagem posterior é comunicada separadamente.
- [ ] Testar por CLI/MCP reais edições entre etapas, diff de adição/exclusão/renomeação, referência Git móvel, conteúdo da geração antiga e recurso que exige preparação. A integração da retomada com diff é revalidada em [#20](https://github.com/juniormartinxo/cartoengram/issues/20).

## Blocked by

- [#6](https://github.com/juniormartinxo/cartoengram/issues/6) — Unificar as respostas e a busca de CLI e MCP
