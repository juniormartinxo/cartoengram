# Cartoengram

Vocabulário do produto de análise de código e de suas relações.

## Linguagem

**Cartoengram**:
Ferramenta que representa símbolos e relações de código em grafos consultáveis por agentes de IA, incluindo relações entre repositórios. É um sucessor independente do GitNexus, com identidade e contratos próprios.
_Evitar_: clone do GitNexus, substituto transparente do GitNexus.

**Integração com agente**:
Conjunto de capacidades que disponibiliza a análise do Cartoengram no fluxo de trabalho de um agente de IA, incluindo sua configuração e orientação de uso.

**Índice**:
Representação consultável dos símbolos e relações de código de um repositório, correspondente ao estado observado na indexação.

**Versão analisada**:
Estado identificado do código sobre o qual uma consulta produz sua resposta. Pode incluir alterações não commitadas e diferir do estado presente após novas edições.
_Evitar_: commit como sinônimo obrigatório de versão analisada.

**Defasagem**:
Diferença entre o estado do código representado no índice e o estado do código que se pretende consultar. Pode existir mesmo sem mudança de commit.

**Resultado parcial**:
Resposta cuja abrangência é limitada por relações não resolvidas ou outras lacunas da análise. A ausência de uma relação nessa resposta não demonstra que ela inexiste no código.
_Evitar_: resultado completo como sinônimo de consulta executada sem erro.

**Análise entre repositórios**:
Investigação das relações de código que atravessam as fronteiras de repositórios distintos e de seu possível impacto sobre os consumidores. O cadastro de vários repositórios, por si só, não representa essas relações.
_Evitar_: consulta individual de vários repositórios como sinônimo desta capacidade.
