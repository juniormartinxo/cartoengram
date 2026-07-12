//! Porte do caminho LITERAL de `processNextjsFetchRoutes`
//! (`call-processor.ts:491-554`) + `routeMatches` (`nextjs.ts:59-80`).
//! Sem `|keys:` no reason (shapes fora do escopo, decisão 1 do SP7):
//! reason final = `fetch-url-match` (+ `|fetches:N` quando N>1 — derivado
//! de `fetch_count` no persist).

use super::FetchEdge;
use super::nextjs::normalize_fetch_url;
use hashbrown::{HashMap, HashSet};

/// Matching URL-only com segmentos dinâmicos `[...]` como wildcards e
/// catch-all `[...param]`/`[[...param]]` no fim da rota.
pub fn route_matches(fetch_url: &str, route_url: &str) -> bool {
    let fetch_parts: Vec<&str> = fetch_url.split('/').filter(|p| !p.is_empty()).collect();
    let route_parts: Vec<&str> = route_url.split('/').filter(|p| !p.is_empty()).collect();

    if let Some(last) = route_parts.last() {
        if last.starts_with("[...") || last.starts_with("[[...") {
            if fetch_parts.len() < route_parts.len() - 1 {
                return false;
            }
            return route_parts[..route_parts.len() - 1]
                .iter()
                .enumerate()
                .all(|(i, part)| {
                    part.starts_with('[')
                        || fetch_parts[i].starts_with('[')
                        || *part == fetch_parts[i]
                });
        }
    }

    if fetch_parts.len() != route_parts.len() {
        return false;
    }
    fetch_parts.iter().enumerate().all(|(i, part)| {
        part.starts_with('[') || route_parts[i].starts_with('[') || *part == route_parts[i]
    })
}

/// Cria as arestas FETCHES: um fetch conecta à PRIMEIRA URL de rota que
/// casa (ordem de inserção do registry) e a TODOS os Route nodes daquela
/// URL (um por verbo); `fetch_count` = nº de chamadas do arquivo que
/// casaram alguma rota; aresta (arquivo, rota) deduplicada (id do oráculo).
pub fn process_fetch_routes(
    fetch_calls: &[(String, String)],
    route_urls: &[(String, Vec<String>)],
) -> Vec<FetchEdge> {
    // Pré-contagem por arquivo: uma vez por CHAMADA que casa alguma URL
    // (independente de quantos verbos a URL carrega).
    let mut route_count_by_file: HashMap<&str, u32> = HashMap::new();
    for (file, url) in fetch_calls {
        let Some(normalized) = normalize_fetch_url(url) else {
            continue;
        };
        if route_urls
            .iter()
            .any(|(route_url, _)| route_matches(&normalized, route_url))
        {
            *route_count_by_file.entry(file.as_str()).or_insert(0) += 1;
        }
    }

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::new();
    for (file, url) in fetch_calls {
        let Some(normalized) = normalize_fetch_url(url) else {
            continue;
        };
        for (route_url, keys) in route_urls {
            if !route_matches(&normalized, route_url) {
                continue;
            }
            let fetch_count = route_count_by_file.get(file.as_str()).copied().unwrap_or(1);
            for key in keys {
                if seen.insert((file.clone(), key.clone())) {
                    out.push(FetchEdge {
                        file_path: file.clone(),
                        route_key: key.clone(),
                        fetch_count,
                    });
                }
            }
            break; // primeira URL que casa (break do oráculo)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_matches_matches_oracle() {
        // Valores de referência extraídos DO ORÁCULO (dist de nextjs.ts)
        // via node, SP7 T5.
        let cases: &[(&str, &str, bool)] = &[
            ("/api/users", "/api/users", true),
            ("/api/users", "/api/items", false),
            ("/api/users/123", "/api/users/[id]", true),
            ("/api/[param]", "/api/[id]", true),
            ("/api/x/y", "/api/x", false),
            ("/api/x", "/api/x/y", false),
            ("/api/a/b/c", "/api/[...slug]", true),
            ("/api", "/api/[...slug]", true),
            ("/", "/api/[...slug]", false),
            ("/api/a/b", "/api/[[...slug]]", true),
            ("/api/users", "/API/users", false),
            ("/x/[param]/z", "/x/[id]/z", true),
            ("/x/a/z", "/x/[id]/w", false),
        ];
        for (fetch, route, expected) in cases {
            assert_eq!(
                route_matches(fetch, route),
                *expected,
                "fetch={fetch:?} route={route:?}"
            );
        }
    }

    fn calls(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter()
            .map(|(f, u)| (f.to_string(), u.to_string()))
            .collect()
    }

    fn edge_view(edges: &[FetchEdge]) -> Vec<(&str, &str, u32)> {
        edges
            .iter()
            .map(|e| (e.file_path.as_str(), e.route_key.as_str(), e.fetch_count))
            .collect()
    }

    #[test]
    fn connects_first_matching_url_to_all_verbs_and_counts_fetches() {
        // /items tem GET e POST (dois keys na mesma URL): consumer sem
        // verbo conecta aos DOIS. a.ts consome 2 rotas → fetches:2 nas
        // duas arestas; b.ts consome 1 → fetch_count 1.
        let route_urls = vec![
            (
                "/items".to_string(),
                vec!["GET /items".to_string(), "POST /items".to_string()],
            ),
            ("/users".to_string(), vec!["/users".to_string()]),
        ];
        let fetch_calls = calls(&[
            ("a.ts", "/items?page=1"),
            ("a.ts", "/users"),
            ("b.ts", "/users"),
            ("b.ts", "/nao-existe"),
        ]);
        let edges = process_fetch_routes(&fetch_calls, &route_urls);
        assert_eq!(
            edge_view(&edges),
            vec![
                ("a.ts", "GET /items", 2),
                ("a.ts", "POST /items", 2),
                ("a.ts", "/users", 2),
                ("b.ts", "/users", 1),
            ]
        );
    }

    #[test]
    fn first_matching_route_url_wins_and_edges_dedup() {
        // Duas URLs de rota casam o mesmo fetch dinâmico — só a PRIMEIRA
        // (ordem do registry) conecta (break do oráculo). Duas chamadas
        // iguais no mesmo arquivo → 1 aresta (dedup por id).
        let route_urls = vec![
            ("/api/[id]".to_string(), vec!["/api/[id]".to_string()]),
            ("/api/fixo".to_string(), vec!["/api/fixo".to_string()]),
        ];
        let fetch_calls = calls(&[("a.ts", "/api/fixo"), ("a.ts", "/api/fixo")]);
        let edges = process_fetch_routes(&fetch_calls, &route_urls);
        assert_eq!(edge_view(&edges), vec![("a.ts", "/api/[id]", 2)]);
    }

    #[test]
    fn non_static_urls_are_skipped() {
        let route_urls = vec![("/x".to_string(), vec!["/x".to_string()])];
        let fetch_calls = calls(&[("a.ts", "relativo/x"), ("a.ts", "/a+b")]);
        assert!(process_fetch_routes(&fetch_calls, &route_urls).is_empty());
    }
}
