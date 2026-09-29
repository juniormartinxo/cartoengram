# T16: Instalar, diagnosticar e remover a integração Claude Code

Publicado em [#17](https://github.com/juniormartinxo/cartoengram/issues/17) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US01, US03, US04, US05, US06, US07, US08, US38. Aceites relacionados: A16. Decisões: 1: adaptadores; 8.

## What to build

Entregar setup/doctor/uninstall para Claude Code em Linux x86_64, com a infraestrutura compartilhada de recibos e gerenciamento que será reutilizada pelo Codex. O usuário consegue repetir a instalação e preservar suas outras configurações.

## Acceptance criteria

- [ ] setup --client claude usa interfaces suportadas e o escopo efetivo de usuário/perfil ativo; registrar executável MCP stdio e skill, sem depender do cwd do servidor ou alterar instruções dos projetos. Confirmar interfaces/perfis nas versões usadas.
- [ ] Manter recibos verificáveis de versão/conteúdo dos recursos gerenciados. Setup repetido é idempotente; atualização gerenciada é recuperável; recurso alheio ou editado produz INTEGRATION_CONFLICT sem sobrescrita cega.
- [ ] Entregar skill com seleção explícita de repositório, query/context/impact/detect_changes, versão/defasagem/abrangência, espera/retomada e ações de falha. Não instalar hooks.
- [ ] doctor --client claude é somente leitura e verifica executável, bibliotecas nativas reais, servidor, handshake/ferramentas, skills, precedência e jobs/índices legados ou falhos do repositório selecionado. Distinguir configuração, protocolo acessível e uso real qualificado.
- [ ] Diagnóstico informa ações suportadas quando política do cliente impedir ativação; não modifica permissões, indexa todos os registros, imprime configurações completas/credenciais ou introduz telemetria.
- [ ] uninstall --client claude remove apenas recursos do recibo ainda iguais ao gerenciado; preservar edições do usuário, outros servidores, código, índices e modelos. Repetição é segura e informa itens preservados.
- [ ] Testar em perfil isolado com configurações alheias e alteradas, falha entre etapas, reconciliação, handshake e carregamento dos arquivos gerenciados. Build via Cargo é admitido; nenhum runtime Node/postinstall é exigido pelo núcleo. A sessão real e a ativação comportamental da skill são aceites de [#20](https://github.com/juniormartinxo/cartoengram/issues/20).

## Blocked by

- [#8](https://github.com/juniormartinxo/cartoengram/issues/8) — Recuperar falhas e conservar a continuidade
- [#10](https://github.com/juniormartinxo/cartoengram/issues/10) — Alinhar conteúdo e alterações à versão analisada
