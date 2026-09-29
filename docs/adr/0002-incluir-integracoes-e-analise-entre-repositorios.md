---
status: accepted
date: 2026-09-25
---

# Incluir integrações e evoluir para análise entre repositórios

O produto pretendido inclui integrações com agentes e análise entre repositórios. Na resposta explícita às perguntas Q4–Q5, o usuário definiu Claude Code e Codex como clientes iniciais e análise individual por repositório no começo, com expansão futura para análise entre repositórios prevista na arquitetura. Essa entrega em etapas mantém a prioridade de confiabilidade do [ADR 0001](0001-sucessor-independente-com-foco-em-confiabilidade.md) e evita exigir toda a análise entre projetos antes de validar o uso em cada repositório.

## Consequências

- Claude Code e Codex devem ser atendidos na entrega inicial via MCP e skills que orientam consultas conforme a tarefa. Hooks e consultas disparadas automaticamente durante a edição ficam para uma etapa posterior à validação desse fluxo, conforme Q6.
- O alvo inicial é Linux x86_64, com instalação e dependências nativas validadas. macOS e Windows não são requisitos dessa etapa, conforme Q13.
- A integração inclui comandos `setup`, `doctor` e `uninstall`, preservando as configurações existentes dos clientes. O aceite exige uso real em Claude Code e Codex, além de testes do protocolo MCP, conforme Q14.
- A entrega inicial analisa cada repositório individualmente. A exclusão de grupos/análise entre repositórios da [spec 001](../specs/001-spec-v1.md) continua válida para essa etapa.
- A expansão para análise entre repositórios é parte do objetivo do produto. A arquitetura deve preservar a identidade do repositório nas referências de código e permitir conectar índices no futuro; o mecanismo e os contratos dessa expansão ainda serão desenhados.
- Tipos de comunicação entre projetos, composição dos grupos e critérios de evidência das relações ficam para o desenho da expansão.
- A inclusão destas capacidades não implica compatibilidade integral com os formatos do GitNexus.
- Esta é uma decisão de escopo e de sequência de entrega. A política de qualificação está no [ADR 0004](0004-qualificar-pelo-codigo-e-pelo-uso-real.md), concretizada na [spec técnica #1](https://github.com/juniormartinxo/cartoengram/issues/1). O [plano de implementação](../plans/001-consultas-confiaveis/README.md) foi aprovado e publicado em 19 tarefas. A implementação e a execução dos aceites permanecem pendentes; nenhuma capacidade nova é declarada implementada.
