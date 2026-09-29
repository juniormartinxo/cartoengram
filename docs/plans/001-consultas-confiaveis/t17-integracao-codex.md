# T17: Integrar Codex e reconciliar os dois clientes

Publicado em [#18](https://github.com/juniormartinxo/cartoengram/issues/18) após aprovação da decomposição em 2026-09-25. Label: `ready-for-agent`. Esta cópia registra o corpo publicado; andamento e dependências atuais são acompanhados no GitHub.

## Parent

[Spec #1 — consultas confiáveis com indexação sob demanda e integração Claude Code/Codex](https://github.com/juniormartinxo/cartoengram/issues/1). Histórias: US02, US03, US04, US05, US06, US07, US08, US38. Aceites relacionados: A16. Decisões: 8.

## What to build

Adicionar o adaptador Codex sobre o gerenciamento já entregue para Claude e concluir a operação conjunta. Cada cliente mantém sua configuração própria, mas usa o mesmo contrato do Cartoengram.

## Acceptance criteria

- [ ] setup/doctor/uninstall --client codex respeitam usuário/perfil e diretórios efetivos, usando as interfaces suportadas nas versões verificadas. Configurar MCP stdio e a skill correspondente sem presumir diretório padrão.
- [ ] Reutilizar recibos, idempotência, atualização recuperável, detecção INTEGRATION_CONFLICT e remoção somente de conteúdo gerenciado intacto.
- [ ] A skill Codex cobre seleção explícita, consultas, alterações, versão/defasagem/abrangência, retomada e falhas; ambos os clientes recebem orientação equivalente sem hooks.
- [ ] Implementar --client all com resultado por cliente: falha parcial não esconde o sucesso do outro, e repetição reconcilia o estado. Operações em um cliente não sobrescrevem ou removem recursos do outro.
- [ ] Doctor somente lê e distingue configurado, protocolo acessível e uso real qualificado; verifica precedência, dependências, MCP/skills e estado do repositório, sem alterar aprovações ou vazar segredos.
- [ ] Em perfis isolados, testar ambos os clientes, configuração alheia, recurso editado, falhas parciais, repetição de setup/uninstall e handshake real. Remoção preserva fontes, índices, modelos e outros servidores.
- [ ] Registrar versões e modo de instalação Linux x86_64. A evidência de protocolo não fecha A18: sessões reais e ativação das skills permanecem em [#20](https://github.com/juniormartinxo/cartoengram/issues/20).

## Blocked by

- [#17](https://github.com/juniormartinxo/cartoengram/issues/17) — Instalar, diagnosticar e remover a integração Claude Code
