# T03: Indexar uma captura coerente do código

Publicado em [#4](https://github.com/juniormartinxo/cartoengram/issues/4) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US13, US14, US20, US21, US22, US28. Aceites relacionados: A03, A04, A08. Decisões: 3.

## What to build

Fazer analyze produzir banco, conteúdo e metadados derivados de uma única captura verificável, mesmo enquanto o desenvolvedor edita o checkout. Entregar também a verificação de defasagem que será usada pelas consultas automáticas.

## Acceptance criteria

- [ ] Capturar uma fonte imutável consumida por parsing, resolução, insights, conteúdo e, quando habilitados, embeddings. Nenhuma dessas etapas completa a geração relendo arquivos vivos.
- [ ] Materializar version_id, manifesto de todos os insumos consumidos, opções efetivas, versões de schema/indexador, HEAD opcional e espaço para recibos de abrangência; recibos ausentes continuam unknown.
- [ ] Detectar adição, edição sem commit, remoção, renomeação, configuração/regras de exclusão e conteúdo com tamanho/mtime preservados. Preservar exclusões existentes, registrar omissões relevantes e excluir o próprio armazenamento/temporários.
- [ ] Comparar a captura com nova observação de conteúdo/configuração. No máximo duas tentativas por trabalho; instabilidade termina em SOURCE_CHANGED_DURING_CAPTURE com ação e preserva o índice anterior.
- [ ] Depois da captura, concluir sobre aqueles conteúdos sem reinício por novas edições; verificar e registrar diferenças posteriores. Ausência de Git não impede current quando os conteúdos/configurações foram verificados.
- [ ] Exercitar analyze e leitura do índice real com barreiras de teste durante captura/construção: símbolos, conteúdo e manifesto concordam; configuração e conteúdo de mesmo tamanho/mtime invalidam a comparação. A03–A04 nas consultas automáticas são completados em [#7](https://github.com/juniormartinxo/cartoengram/issues/7).

## Blocked by

- [#3](https://github.com/juniormartinxo/cartoengram/issues/3) — Selecionar e isolar repositórios e worktrees
