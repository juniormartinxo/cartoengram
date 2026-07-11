// Harness de equivalência (SP6 Task 2): roda o Leiden VENDORIZADO do oráculo
// sobre um grafo JSON (stdin: {nodes: N, edges: [[a,b],...]}) com o RNG
// semeado do community-processor (mulberry32, seed 0xc0de) e imprime
// {communities: {"0": c0, ...}, count, modularity}.
//
// Executado com CWD no repo do gitnexus (para resolver graphology/mnemonist
// do node_modules deles) — ver tests/equivalence.rs.

import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';

const GITNEXUS = process.env.GITNEXUS_DIR;
const require = createRequire(GITNEXUS + '/package.json');

const Graph = require('graphology');
const leiden = require(GITNEXUS + '/vendor/leiden/index.cjs');

function createSeededRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const input = JSON.parse(readFileSync(0, 'utf8'));
const g = new Graph({ type: 'undirected', allowSelfLoops: false });
for (let i = 0; i < input.nodes; i++) g.addNode(String(i));
for (const [a, b] of input.edges) g.addEdge(String(a), String(b));

const details = leiden.detailed(g, {
  resolution: input.resolution ?? 1.0,
  rng: createSeededRng(0xc0de),
});

process.stdout.write(
  JSON.stringify({
    communities: details.communities,
    count: details.count,
    modularity: details.modularity,
  }),
);
