//! Porte de `route-extractors/nextjs.ts` do oráculo: file path → URL de rota
//! (App Router `app/**/route.ts` restrito a `api/` + Pages Router
//! `pages/api/**`) e normalização de URLs de fetch para matching.

use regex::Regex;
use std::sync::LazyLock;

static APP_ROUTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"app/(.+?)/route\.(ts|js|tsx|jsx)$").unwrap());
static PAGES_ROUTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"pages/(api/.+?)\.(ts|js|tsx|jsx)$").unwrap());
pub(super) static ROUTE_GROUP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\([^)]+\)/?").unwrap());
static TEMPLATE_EXPR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{[^}]+\}").unwrap());
static FILE_EXT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(php|asp|aspx|jsp|cgi)$").unwrap());

/// Converte um path Next.js na URL da rota de API, ou None se o path não é
/// um route handler reconhecido. App Router exige segmento `api/` (evita
/// ruído de handlers page-level que fetch() nunca casaria); route groups
/// `(admin)` são removidos. Pages Router: `pages/api/**.*` com `/index`
/// final removido. Parâmetros `[id]`/`[...slug]` ficam literais.
pub fn nextjs_file_to_route_url(file_path: &str) -> Option<String> {
    let normalized = file_path.replace('\\', "/");

    if let Some(caps) = APP_ROUTE_RE.captures(&normalized) {
        let stripped = ROUTE_GROUP_RE.replace_all(&caps[1], "");
        if !stripped.starts_with("api/") && stripped != "api" {
            return None;
        }
        return Some(format!("/{stripped}"));
    }

    if let Some(caps) = PAGES_ROUTE_RE.captures(&normalized) {
        let mut route = format!("/{}", &caps[1]);
        if let Some(base) = route.strip_suffix("/index") {
            route = base.to_string();
        }
        return Some(route);
    }

    None
}

/// Normaliza uma URL de fetch para casar com padrões de rota: remove query
/// string, troca expressões de template-literal `${x}` por `[param]`, remove
/// backticks das pontas e extensões de arquivo (.php/.asp/...). None para
/// URLs não resolvíveis estaticamente (concatenação `+`, chamada `(`) ou
/// não-absolutas (sem `/` inicial).
pub fn normalize_fetch_url(raw_url: &str) -> Option<String> {
    let url = raw_url.split('?').next().unwrap_or("");
    let url = TEMPLATE_EXPR_RE.replace_all(url, "[param]");
    // O oráculo remove UM backtick de cada ponta (/^`|`$/g).
    let url = url.strip_prefix('`').unwrap_or(&url);
    let url = url.strip_suffix('`').unwrap_or(url);
    let url = FILE_EXT_RE.replace(url, "");

    if url.contains('+') || url.contains('(') {
        return None;
    }
    if !url.starts_with('/') {
        return None;
    }

    Some(url.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valores de referência extraídos DO ORÁCULO (dist compilado de
    // route-extractors/nextjs.ts) via node, SP7 T1. Inclui os quirks reais:
    // `webapp/` casa o substring `app/`; `app/dashboard/route.ts` → None
    // (sem segmento api/); page.tsx nunca é rota de API.

    #[test]
    fn nextjs_file_to_route_url_matches_oracle() {
        let cases: &[(&str, Option<&str>)] = &[
            ("app/api/grants/route.ts", Some("/api/grants")),
            ("app/api/route.ts", Some("/api")),
            ("app/(admin)/api/users/route.ts", Some("/api/users")),
            ("app/(admin)/(v2)/api/users/route.ts", Some("/api/users")),
            ("app/dashboard/route.ts", None),
            ("app/dashboard/settings/route.tsx", None),
            ("src/app/api/x/[id]/route.ts", Some("/api/x/[id]")),
            ("app/api/[...slug]/route.js", Some("/api/[...slug]")),
            ("app/api/[[...slug]]/route.jsx", Some("/api/[[...slug]]")),
            ("app/api/users/page.tsx", None),
            ("app/(group)/route.ts", None),
            (r"app\api\grants\route.ts", Some("/api/grants")),
            ("webapp/api/route.ts", Some("/api")),
            ("app/api/route.md", None),
            ("pages/api/users.ts", Some("/api/users")),
            ("pages/api/users/index.ts", Some("/api/users")),
            ("pages/api/users/[id].ts", Some("/api/users/[id]")),
            ("pages/api/index.ts", Some("/api")),
            ("src/pages/api/nested/deep.js", Some("/api/nested/deep")),
            ("pages/about.tsx", None),
            ("pages/api/v1/items.jsx", Some("/api/v1/items")),
            ("components/button.tsx", None),
        ];
        for (path, expected) in cases {
            assert_eq!(
                nextjs_file_to_route_url(path).as_deref(),
                *expected,
                "path={path:?}"
            );
        }
    }

    #[test]
    fn normalize_fetch_url_matches_oracle() {
        let cases: &[(&str, Option<&str>)] = &[
            ("/api/users?page=1", Some("/api/users")),
            ("/api/users/${id}", Some("/api/users/[param]")),
            ("`/api/users/${id}`", Some("/api/users/[param]")),
            ("`/api/x?y=${z}`", Some("/api/x")),
            ("/api/upload.php", Some("/api/upload")),
            ("/api/x.aspx", Some("/api/x")),
            ("/api/y.jsp", Some("/api/y")),
            ("/a+b", None),
            ("/api/(group)/x", None),
            ("api/users", None),
            ("https://x.com/api", None),
            ("/api/users#frag", Some("/api/users#frag")),
            ("", None),
            ("/", Some("/")),
            ("/api/users/", Some("/api/users/")),
        ];
        for (url, expected) in cases {
            assert_eq!(
                normalize_fetch_url(url).as_deref(),
                *expected,
                "url={url:?}"
            );
        }
    }
}
