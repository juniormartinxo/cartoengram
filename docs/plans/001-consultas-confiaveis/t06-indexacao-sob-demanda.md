# T06: Atualizar sob demanda com espera e retomada

Publicado em [#7](https://github.com/juniormartinxo/cartoengram/issues/7) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US11, US12, US13, US14, US15, US16, US17, US18, US19, US21, US22. Aceites relacionados: A01, A02, A03, A04, A05, A06, A07, A08, A11, A12, A15. Decisões: 2: primeira consulta; 3; 4; 6.

## What to build

Conectar as consultas ao coordenador e a um trabalhador local persistente iniciado sob demanda. A primeira consulta e consultas após edições usam o mesmo caminho; vários processos compartilham a preparação e podem retomar perguntas distintas.

## Acceptance criteria

- [ ] Iniciar preparação apenas para o repositório consultado; verificar a captura/configuração e reutilizar a mesma versão sem reconstrução quando não houver mudanças. Migrar legado para geração compatível sem declarar seus recibos antigos como atuais.
- [ ] Persistir jobs com checking/capturing/building/publishing e terminais succeeded/failed. O trabalhador do próprio produto sobrevive ao retorno indexing, EOF do MCP e encerramento normal do cliente iniciador.
- [ ] Usar a exclusão entre processos de [#5](https://github.com/juniormartinxo/cartoengram/issues/5) para todos os caminhos, incluindo analyze. Requisições equivalentes compartilham o job; opções incompatíveis retornam INDEX_OPTIONS_CONFLICT com trabalho ativo e próxima ação.
- [ ] Aplicar wait_ms/--wait-ms, padrão 5.000 ms, contando desde antes da verificação de defasagem; zero devolve andamento se houver preparação. Retornar indexing com fase, job_id, resume_token e retry_after_ms, sem data final, percentuais ou ETA inventados.
- [ ] Vincular token opaco a repo_id, contrato, job, ferramenta e argumentos normalizados. A mesma ferramenta/CLI aceita resume_token/--resume-token em lugar da pergunta; repetição válida não cria trabalho, mistura argumentos ou troca geração.
- [ ] Retomada concluída lê a geração do seu job e informa mudanças posteriores; nova consulta reavalia os insumos. Edições após captura não reiniciam indefinidamente a construção.
- [ ] Habilitar o estado indexing com exit 3 na CLI e sem isError no MCP. Primeira indexação automática permanece sem embeddings/downloads; recursos leves continuam sem preparação em massa.
- [ ] Demonstrar com CLI/MCP e banco reais a primeira consulta, ausência de mudanças, alterações/configuração, duas consultas e analyze simultâneos, encerramento do iniciador e retomada em outro processo. Medir espera padrão com até 1 s de tolerância de agendamento e zero espera. [#8](https://github.com/juniormartinxo/cartoengram/issues/8) completa recuperação de morte, expiração e retenção.

## Blocked by

- [#6](https://github.com/juniormartinxo/cartoengram/issues/6) — Unificar as respostas e a busca de CLI e MCP
