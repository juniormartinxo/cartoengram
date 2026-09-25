# Skills do Matt Pocock

Instalação local das 25 skills publicadas no [catálogo AI Hero](https://www.aihero.dev/skills), obtidas de [mattpocock/skills](https://github.com/mattpocock/skills) na revisão `c55ee46073ed923f86ce59a5eb3b6d895095d1b7` (versão do conjunto: `1.2.3`).

Cada diretório contém a cópia integral da skill original, incluindo arquivos de apoio. `mattpocock-source.json` registra os caminhos na origem e os hashes SHA-256 de todos os arquivos. A licença está em `LICENSE.mattpocock`.

O Codex encontra as skills em `.agents/skills/`. O Claude Code acessa as mesmas cópias pelos links relativos em `.claude/skills/`. A instalação é restrita a este repositório.

## Configuração do projeto

Configuração concluída: GitHub Issues em `juniormartinxo/cartoengram`, os cinco labels padrão de triagem e documentação de domínio em contexto único. As convenções ficam em `docs/agents/issue-tracker.md`, `docs/agents/triage-labels.md` e `docs/agents/domain.md`; edite esses arquivos diretamente para ajustes. Execute `/setup-matt-pocock-skills` novamente se quiser trocar de tracker ou recomeçar a configuração.

O fluxo principal disponível é `/grill-with-docs` → `/to-spec` → `/to-tickets` → `/implement`, com `/tdd` e `/code-review` como apoio. Cada skill define suas condições de invocação; instalar o conjunto não inicia esse fluxo.

## Histórico e manutenção

Os documentos do processo anterior estão em `docs/archive/`, com avisos de arquivo histórico e sem instruções de invocação do antigo harness. Resultados de qualidade e desempenho permanecem em `docs/status/`. Ambos continuam ignorados pelo Git; consulte-os como evidência dos respectivos ciclos.

Os checks do produto permanecem no `Makefile`, incluindo `make gate`.

Para atualizar as skills, escolha uma nova revisão de `mattpocock/skills`, revise as diferenças e atualize as cópias, a licença e o manifesto de origem em conjunto. O manifesto corresponde às cópias desta instalação; alterações locais exigem registrar sua divergência.
