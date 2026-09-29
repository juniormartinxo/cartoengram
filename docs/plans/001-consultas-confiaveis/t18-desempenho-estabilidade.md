# T18: Medir desempenho e estabilidade com escopo comparável

Publicado em [#19](https://github.com/juniormartinxo/cartoengram/issues/19) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US32, US36. Aceites relacionados: A05, A06, A07, A09. Decisões: Testing: Desempenho e estabilidade.

## What to build

Adequar o protocolo de medição e executar a qualificação de desempenho/estabilidade sobre a implementação consolidada. Os resultados devem permitir decidir se O1/O3 foram atingidos, inclusive quando a conclusão for não qualificado.

## Acceptance criteria

- [ ] Fixar commits das ferramentas/corpora, hardware, opções, linguagens/arquivos processados e capacidades ligadas. Comparar o mesmo trabalho; explicitar diferenças de cobertura.
- [ ] Executar aquecimento e cinco medidas completas por ferramenta no corpus GitNexus sem embeddings; publicar todas, mediana de tempo e maior RSS observado. Medir a árvore de processos, incluindo trabalhador.
- [ ] Separar captura, construção, publicação, verificação sem mudanças e execução de consulta. Não usar apenas o tempo/RSS do cliente nem selecionar a rodada mais rápida.
- [ ] Avaliar O1 (RSS <2 GB) e O3 (mediana de analyze <=50% da mediana GitNexus na mesma máquina). Se o escopo não for comparável, registrar O3 não qualificado; dados de agosto não substituem a execução.
- [ ] Executar três ciclos completos para cada repositório de stress: GitNexus, zellij, d3, echarts e claude-code. Relatar crashes, publicações inconsistentes e trabalhos presos; o alvo é zero.
- [ ] Publicar comandos, versões e artefatos reproduzíveis; insumos indisponíveis permanecem pendentes. Esta tarefa entrega medição/protocolo e o veredito, não presume sucesso das metas.
- [ ] Falhas de meta/estabilidade são impedimentos explícitos para concluir [#20](https://github.com/juniormartinxo/cartoengram/issues/20) e a entrega. Correções devem ter diagnóstico e escopo próprio; não reduzir análise nem mudar o limiar para declarar aprovação.

## Blocked by

- [#10](https://github.com/juniormartinxo/cartoengram/issues/10) — Alinhar conteúdo e alterações à versão analisada
- [#12](https://github.com/juniormartinxo/cartoengram/issues/12) — Qualificar relações Python contra o corpus
- [#13](https://github.com/juniormartinxo/cartoengram/issues/13) — Qualificar relações Rust contra o corpus
- [#14](https://github.com/juniormartinxo/cartoengram/issues/14) — Qualificar relações JavaScript e TypeScript
- [#15](https://github.com/juniormartinxo/cartoengram/issues/15) — Qualificar TSX e a atribuição de usos JSX
- [#16](https://github.com/juniormartinxo/cartoengram/issues/16) — Qualificar a relevância da busca nas duas interfaces
