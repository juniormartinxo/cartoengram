---
status: accepted
date: 2026-09-25
---

# Qualificar pelo código e pelo uso real dos agentes

A correção será julgada por um corpus versionado com respostas esperadas verificadas no próprio código, medindo relações perdidas e relações apontadas indevidamente nas cinco linguagens atuais: Python, TypeScript, TSX, JavaScript e Rust. O GitNexus permanece como comparador, permitindo identificar divergências sem transformar seus resultados em verdade absoluta; essa política substitui a igualdade com o oráculo como critério suficiente de correção. O aceite das integrações exige uso real em Claude Code e Codex, além dos testes de protocolo, conforme Q14–Q15.

## Consequências

- Cada divergência relevante deve ser julgada pela evidência no código e pelo significado da relação, incluindo diferenças de granularidade entre símbolos.
- Contagens iguais de nós ou arestas não demonstram que as mesmas relações foram encontradas. Os testes de comparação existentes continuam úteis, mas não bastam para qualificar a correção.
- A qualificação precisa cobrir os comportamentos aprovados no [ADR 0003](0003-atualizar-sob-demanda-e-explicitar-limites.md): primeiro uso, edição sem commit, espera e continuidade, concorrência, falha, uso explícito de índice anterior, versão analisada e resultado parcial.
- A instalação, o diagnóstico, a remoção e o uso das skills precisam ser exercitados nos dois clientes. Um harness que fala JSON-RPC não substitui essa evidência.
- Os alvos existentes da [spec 001](../specs/001-spec-v1.md) permanecem: pico de RSS inferior a 2 GB no corpus GitNexus sem embeddings e tempo de `analyze` completo de no máximo 50% do GitNexus na mesma máquina. Q16 exige novas medições com corpus, versões, opções e escopo de análise comparáveis.
- Reduções de cobertura ou de trabalho executado precisam aparecer no relatório comparativo. Ganhos de desempenho não demonstram, por si só, equivalência funcional.

## Qualificação ainda não executada

Esta decisão define a política de aceite. A seleção final dos casos, as relações esperadas e os limites quantitativos de qualidade precisam ser explicitados na especificação e no protocolo de avaliação antes da implementação correspondente; não há aprovação para inferi-los dos resultados obtidos depois. Os números históricos de desempenho e as validações anteriores não qualificam os novos comportamentos.
