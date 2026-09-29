# T07: Recuperar falhas e conservar a continuidade

Publicado em [#8](https://github.com/juniormartinxo/cartoengram/issues/8) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US16, US17, US23, US24, US25. Aceites relacionados: A07, A09, A10, A11, A12. Decisões: 2: legado; 4; 5; 6.

## What to build

Concluir o ciclo de vida dos trabalhos e gerações quando o trabalhador morre, a publicação falha ou uma consulta é retomada depois. Permitir uso explícito da última geração válida com defasagem visível.

## Acceptance criteria

- [ ] Detectar morte/reinício pelo bloqueio real e identidade do processo, sem depender apenas de PID ou idade do status. Retomada retorna INDEX_WORKER_LOST ou falha correspondente; não permanece indexing indefinidamente.
- [ ] Falhas de captura, construção e publicação devolvem código/causa/ação e informam geração anterior disponível. Mesmo estado já falho só repete com retry_index=true/--retry-index, analyze explícito ou mudança de insumos.
- [ ] allow_stale/--allow-stale, padrão false, é a escolha explícita para ler a última geração válida quando a preparação não fornece nova. Identificar versão e defasagem, preservar a falha relevante e não cancelar trabalho ativo.
- [ ] Validar tokens adulterados, cruzados entre repositórios/ferramentas/argumentos e versões de contrato; retornar CONTINUATION_INVALID. A repetição válida é idempotente mesmo após outra geração ser publicada.
- [ ] Conservar tokens e gerações por uma hora após conclusão por padrão, com configuração e expires_at quando conhecido; leitores ativos prolongam proteção. Expiração retorna CONTINUATION_EXPIRED com ação de nova consulta, sem trocar a versão.
- [ ] Coletar somente gerações sem leitor/retenção/continuidade, preservando ativa e última válida para recuperação. Não apagar temporários de escritor ativo; falhas na migração de legado mantêm sua geração reconhecível, sem falso current.
- [ ] Exercitar morte de trabalhador, reinício de cliente, captura/publicação falha, repetição controlada, índice antigo explícito, tokens inválidos/expirados e coleta com leitores reais. Usar relógio/barreiras controláveis apenas para tornar essas condições determinísticas.

## Blocked by

- [#7](https://github.com/juniormartinxo/cartoengram/issues/7) — Atualizar sob demanda com espera e retomada
