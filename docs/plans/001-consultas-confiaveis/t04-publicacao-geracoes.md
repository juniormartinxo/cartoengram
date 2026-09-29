# T04: Publicar gerações sem interromper leitores

Publicado em [#5](https://github.com/juniormartinxo/cartoengram/issues/5) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US20, US23, US28, US32. Aceites relacionados: A09, A12. Decisões: 4: exclusão de escritores; 5.

## What to build

Substituir a troca separada de banco e metadados pela publicação de uma geração completa. Consultas CLI/MCP continuam lendo uma versão fixa durante reconstruções e falhas.

## Acceptance criteria

- [ ] Construir em geração separada, fechar o escritor e validar leitura antes de trocar uma única referência ativa, atomicamente no mesmo filesystem, com ordenação de persistência adequada à recuperação.
- [ ] A geração reúne banco, manifesto e metadados. Falha antes da publicação preserva a anterior; interrupções em cada etapa resultam em geração completa recuperável ou erro acionável, incluindo INDEX_PUBLICATION_FAILED.
- [ ] Coordenar todos os escritores existentes, inclusive analyze, por bloqueio de sistema operacional por repo_id. Um processo nunca escreve na base aberta por leitores de outra geração; preparar essa exclusão para o trabalhador de [#7](https://github.com/juniormartinxo/cartoengram/issues/7).
- [ ] Leitores fixam conexões read-only até terminar; caches usam repo_id e version_id. Leitores novos observam a geração publicada e leitores antigos podem concluir na anterior.
- [ ] Tratar o registro global como descoberta. Uma falha de atualização dele após publicar não invalida o banco; o estado deve ser diagnosticável e reconciliável.
- [ ] Remover apenas temporários comprovadamente órfãos; preservar gerações em leitura, ativa e última válida. Adiar a coleta que depende de continuidade para [#8](https://github.com/juniormartinxo/cartoengram/issues/8).
- [ ] Testar com banco e processos reais leitores simultâneos, disputa de analyze, falhas/interrupções antes e depois da troca e falha do registro. Nenhuma resposta combina banco e metadados de versões distintas.

## Blocked by

- [#4](https://github.com/juniormartinxo/cartoengram/issues/4) — Indexar uma captura coerente do código
