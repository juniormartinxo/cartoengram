//! Porte de `route-extractors/route-path.ts` do oráculo: a identidade do
//! Route node `(method, url)` (#2289) e as normalizações puras de string
//! compartilhadas entre detecção de rotas e resolução de handler.

const VALID_HTTP_METHODS: [&str; 9] = [
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT",
];

/// Junta o path da rota com o prefixo opcional numa URL normalizada de barra
/// inicial: colapsa barras duplicadas, remove as finais; vazio degrada p/ `/`.
/// Prefixo vazio/só-barras se comporta como ausente (falsy no oráculo).
pub fn normalize_extracted_route_path(route_path: &str, prefix: Option<&str>) -> String {
    let path_part = route_path.trim().trim_matches('/');
    let prefix_part = prefix.map_or("", |p| p.trim().trim_matches('/'));
    let joined = if prefix_part.is_empty() {
        format!("/{path_part}")
    } else if path_part.is_empty() {
        format!("/{prefix_part}")
    } else {
        format!("/{prefix_part}/{path_part}")
    };
    let mut collapsed = String::with_capacity(joined.len());
    for ch in joined.chars() {
        if ch == '/' && collapsed.ends_with('/') {
            continue;
        }
        collapsed.push(ch);
    }
    if collapsed.is_empty() {
        "/".to_string()
    } else {
        collapsed
    }
}

/// Canonicaliza o verbo HTTP para a coluna do Route node e para a identidade:
/// verbo padrão em uppercase, `"*"` preservado (rota method-agnostic), e
/// não-verbo (Laravel `resource`/`apiResource`, vazio) → None.
pub fn normalize_route_method(raw: Option<&str>) -> Option<String> {
    let verb = raw?.trim().to_uppercase();
    if verb == "*" {
        return Some(verb);
    }
    VALID_HTTP_METHODS.contains(&verb.as_str()).then_some(verb)
}

/// Identidade do Route node: `"METHOD url"` quando o verbo é conhecido e
/// específico; só a URL quando None/vazio (filesystem routes) ou `"*"`
/// (method-agnostic) — mantém esses ids byte-idênticos aos URL-only.
pub fn route_node_key(method: Option<&str>, url: &str) -> String {
    match method {
        Some(m) if !m.is_empty() && m != "*" => format!("{m} {url}"),
        _ => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valores de referência extraídos DO ORÁCULO (dist compilado de
    // route-extractors/route-path.ts) via node, SP7 T1.

    #[test]
    fn normalize_extracted_route_path_matches_oracle() {
        let cases: &[(&str, Option<&str>, &str)] = &[
            ("users", Some("/api"), "/api/users"),
            ("/users/", None, "/users"),
            ("", None, "/"),
            ("", Some("/api"), "/api"),
            ("//a//b//", Some("///c//"), "/c/a/b"),
            ("users", Some("api"), "/api/users"),
            ("  users  ", Some("  /api  "), "/api/users"),
            ("/", Some("/"), "/"),
            ("a/b", None, "/a/b"),
            ("{id}", Some("/api/v1"), "/api/v1/{id}"),
        ];
        for (path, prefix, expected) in cases {
            assert_eq!(
                normalize_extracted_route_path(path, *prefix),
                *expected,
                "path={path:?} prefix={prefix:?}"
            );
        }
    }

    #[test]
    fn normalize_route_method_matches_oracle() {
        let cases: &[(Option<&str>, Option<&str>)] = &[
            (Some("get"), Some("GET")),
            (Some("POST"), Some("POST")),
            (Some(" delete "), Some("DELETE")),
            (Some("*"), Some("*")),
            (Some("resource"), None),
            (Some("apiResource"), None),
            (Some(""), None),
            (Some("FETCH"), None),
            (None, None),
            (Some("options"), Some("OPTIONS")),
        ];
        for (raw, expected) in cases {
            assert_eq!(
                normalize_route_method(*raw).as_deref(),
                *expected,
                "raw={raw:?}"
            );
        }
    }

    #[test]
    fn route_node_key_matches_oracle() {
        let cases: &[(Option<&str>, &str, &str)] = &[
            (Some("GET"), "/x", "GET /x"),
            (Some("POST"), "/x", "POST /x"),
            (None, "/x", "/x"),
            (Some("*"), "/x", "/x"),
            (Some(""), "/x", "/x"),
        ];
        for (method, url, expected) in cases {
            assert_eq!(route_node_key(*method, url), *expected, "method={method:?}");
        }
    }
}
