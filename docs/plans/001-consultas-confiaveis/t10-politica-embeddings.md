# T10: Preservar opções e explicitar degradação semântica

Publicado em [#11](https://github.com/juniormartinxo/cartoengram/issues/11) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US29, US30. Aceites relacionados: A17. Decisões: 3: captura; 7.

## What to build

Manter as escolhas de análise nas atualizações automáticas e reutilizar embeddings somente quando forem compatíveis com a geração. Indisponibilidade semântica fica visível ao agente.

## Acceptance criteria

- [ ] Persistir opções efetivas por repo_id e preservá-las em atualização/retomada. Primeira consulta estrutural usa política sem embeddings e não solicita download de modelo.
- [ ] Habilitação de embeddings é explícita. Compatibilidade exige conteúdo, modelo, dimensões e versão de preparação; vetores incompatíveis não são apresentados como atuais.
- [ ] Embeddings usam a captura imutável de [#4](https://github.com/juniormartinxo/cartoengram/issues/4). Alterações durante a construção não vinculam vetores de arquivo vivo a símbolos de outro conteúdo.
- [ ] Quando a capacidade semântica configurada não puder ser produzida, sinalizar a degradação e seu efeito no modo de busca; permitir lexical sem afirmar equivalência de ranking.
- [ ] Preservar a geração anterior e a política explícita de recuperação de [#8](https://github.com/juniormartinxo/cartoengram/issues/8), sem fallback silencioso nem apagar modelos/estado útil após falha. Opções concorrentes incompatíveis mantêm INDEX_OPTIONS_CONFLICT.
- [ ] Exercitar por CLI/MCP índice sem embeddings, atualização compatível, mudança de conteúdo/modelo/opções e indisponibilidade do modelo. Confirmar que a primeira consulta lexical não depende de API de LLM ou download.

## Blocked by

- [#8](https://github.com/juniormartinxo/cartoengram/issues/8) — Recuperar falhas e conservar a continuidade
