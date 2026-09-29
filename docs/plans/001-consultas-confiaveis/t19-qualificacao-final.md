# T19: Qualificar a entrega e o uso real em Claude Code e Codex

Publicado em [#20](https://github.com/juniormartinxo/cartoengram/issues/20) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US01, US02, US32, US35, US36, US38. Aceites relacionados: A01, A02, A03, A04, A05, A06, A07, A08, A09, A10, A11, A12, A13, A14, A15, A16, A17, A18. Decisões: Testing: todos os portões.

## What to build

Consolidar a qualificação no Linux x86_64 com a implementação final, incluindo sessões reais dos clientes. O resultado é um relatório rastreável que distingue comprovado, falho e pendente; esta tarefa só se encerra quando os portões obrigatórios forem satisfeitos.

## Acceptance criteria

- [ ] Mapear A01–A18 a evidências e versões da implementação consolidada. Reutilizar evidência ainda válida e executar verificações de integração afetadas, incluindo token com diff, edições durante construção, leitores/limpeza e instalação após mudanças de contrato.
- [ ] Executar os portões existentes de formatação, lint, testes do workspace e equivalência com o oráculo disponível. Suite skipped, dependência ausente ou resultado histórico não é aprovação.
- [ ] Confirmar os conjuntos congelados das cinco linguagens e das vinte referências reais obrigatórias, FP=0/FN=0 onde suportado e limitações corretas nos inconclusivos; confirmar busca relevante no top 5 em pelo menos nove das dez consultas e casos antigos preservados.
- [ ] Exigir O1/O3 qualificados e stress sem crashes/publicações inconsistentes/jobs presos no relatório de [#19](https://github.com/juniormartinxo/cartoengram/issues/19). Meta falha, escopo incomparável ou correção pendente mantém esta tarefa aberta.
- [ ] Instalar e exercitar setup repetido, doctor, carregamento de skills e uninstall em Linux x86_64 isolado com configurações alheias e alterações do usuário. Registrar executável, dependências e versões efetivamente usadas.
- [ ] Abrir sessão real de Claude Code e de Codex no mesmo repositório de qualificação: localizar símbolo, consultar contexto/impacto, editar sem commit, observar geração nova, andamento/retomada e resultado parcial.
- [ ] Registrar ferramentas que cada skill levou o agente a usar e a interpretação apresentada ao usuário; preservar perfis pessoais e não capturar credenciais. Help, handshake e harness JSON-RPC isolados não demonstram A18.
- [ ] Se política/acesso impedir uma sessão real, informar ação suportada e manter esse aceite pendente; não alterar permissões ou substituir o cliente por mock.
- [ ] Publicar relatório com commits/versões, comandos, cobertura e limitações. Não executar análise entre repositórios, publicar release nem fechar/modificar a spec-pai automaticamente como parte desta tarefa.

## Blocked by

- [#18](https://github.com/juniormartinxo/cartoengram/issues/18) — Integrar Codex e reconciliar os dois clientes
- [#19](https://github.com/juniormartinxo/cartoengram/issues/19) — Medir desempenho e estabilidade com escopo comparável
