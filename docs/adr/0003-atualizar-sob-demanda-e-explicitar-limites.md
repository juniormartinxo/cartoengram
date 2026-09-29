---
status: accepted
date: 2026-09-25
---

# Atualizar o índice sob demanda e explicitar os limites das respostas

Consultas devem provocar atualização automática do índice quando detectarem mudanças no código, inclusive alterações não commitadas; adotamos atualização sob demanda em vez de depender de atualização manual ou reindexar a cada edição. Quando parte das relações não puder ser resolvida, a resposta deve apresentar o que foi encontrado e suas limitações, preservando a distinção entre ausência de dependentes encontrados e evidência suficiente para uma avaliação de baixo impacto. Essas escolhas foram aprovadas em Q7–Q8 e detalhadas em Q9–Q12 para sustentar a confiabilidade priorizada no [ADR 0001](0001-sucessor-independente-com-foco-em-confiabilidade.md).

## Contrato de consulta aprovado

- **Primeiro uso:** uma consulta pode criar automaticamente o índice do repositório selecionado, seguindo as mesmas regras de espera, progresso e falha de uma atualização.
- **Espera:** o orçamento inicial para aguardar indexação é de 5 segundos, configurável, conforme Q16. Se a atualização ainda estiver em andamento, a consulta devolve esse estado com continuidade explícita para retomar; a indexação continua depois do retorno.
- **Concorrência:** consultas simultâneas ao mesmo repositório compartilham uma atualização, inclusive quando chegam de processos distintos de Claude Code e Codex, em vez de iniciarem reconstruções independentes.
- **Falha:** a resposta informa o problema e a ação necessária. O índice anterior válido permanece disponível apenas mediante escolha explícita, com sua defasagem identificada; não há fallback silencioso.
- **Coerência:** a resposta corresponde a uma versão analisada coerente e identificada. Edições posteriores são sinalizadas e provocam nova atualização na próxima consulta, em vez de reinícios intermináveis da consulta em andamento.
- **Abrangência:** resultados parciais apresentam o que foi encontrado e os limites da análise. Um resultado vazio não é prova de baixo risco.

## Consequências

- A verificação de defasagem precisa considerar o estado dos arquivos; comparar apenas o commit indexado com HEAD é insuficiente.
- Uma consulta pode exigir trabalho de indexação antes de responder. A implementação precisa coordenar esse trabalho e preservar o último índice válido durante reconstrução e publicação.
- A detecção de mudanças e a construção do índice precisam sustentar a identificação da versão analisada; leituras de momentos diferentes não podem ser apresentadas como uma versão coerente.
- Defasagem e abrangência da análise são dimensões distintas: um índice atualizado pode produzir resultado parcial por limites de resolução.
- A resposta precisa expor as limitações pertinentes à análise. Contagens vazias e execução sem erro, isoladamente, não demonstram completude nem baixo risco.
- Os 5 segundos limitam a espera da consulta pela indexação; não são um limite de duração da indexação nem uma medição de latência já atingida.
- O formato das respostas, a identificação da versão analisada e o mecanismo de continuidade estão concretizados na [spec técnica #1](https://github.com/juniormartinxo/cartoengram/issues/1). A política de qualificação está no [ADR 0004](0004-qualificar-pelo-codigo-e-pelo-uso-real.md). Esta decisão não declara esses comportamentos implementados.
