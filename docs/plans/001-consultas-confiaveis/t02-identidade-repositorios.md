# T02: Selecionar e isolar repositórios e worktrees

Publicado em [#3](https://github.com/juniormartinxo/cartoengram/issues/3) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US09, US10, US37. Aceites relacionados: A12. Decisões: 1; 2.

## What to build

Fazer CLI e MCP selecionarem o repositório de forma inequívoca, com identidade persistente compartilhada. Esta é a primeira extração do coordenador comum: seleção e registro passam por ele antes de receberem preparação automática.

## Acceptance criteria

- [ ] Persistir repo_id associado à raiz canônica do checkout/worktree. Nome serve para apresentação; worktrees diferentes mantêm identidades distintas. A identidade externa de símbolos reserva repo_id, version_id e identificador local.
- [ ] Identidade/caminho explícito têm precedência; nome resolve somente quando único. Sem parâmetro, usar a raiz inequívoca da sessão. Fora dela, informar candidatos/REPO_AMBIGUOUS, inclusive quando só há um registro alheio; nunca escolher o primeiro silenciosamente.
- [ ] Aceitar caminho explícito ainda não registrado e diretório sem Git. Ausência de HEAD não equivale a índice atualizado nem impede análise baseada em conteúdo.
- [ ] Isolar registros e caches por identidade. Escritas concorrentes para repositórios diferentes preservam todas as entradas e sobreviverão à reabertura do registro.
- [ ] Reconhecer índices legados sem inventar recibos de versão ou abrangência. Cadastro, listagem e esquema não iniciam indexação em massa.
- [ ] Demonstrar por CLI e MCP reais dois repositórios homônimos, worktrees, seleção fora de checkout, nome ambíguo e registro concorrente. As relações e conteúdos nunca cruzam identidades. [#7](https://github.com/juniormartinxo/cartoengram/issues/7), [#8](https://github.com/juniormartinxo/cartoengram/issues/8) completam A12 para jobs/tokens.

## Blocked by

Nenhuma; pode começar imediatamente.
