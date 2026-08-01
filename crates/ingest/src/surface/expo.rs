//! Porte de `route-extractors/expo.ts` (file path → URL de screen/API route
//! do Expo Router) e da desambiguação de roots `app/` de
//! `pipeline-phases/routes.ts:174-193` do oráculo (Expo vs Next.js,
//! monorepo-safe).

use hashbrown::HashSet;
use regex::Regex;
use std::sync::LazyLock;

use super::nextjs::ROUTE_GROUP_RE;

static DTS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.d\.tsx?$").unwrap());
static APP_FILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"app/(.+)\.(tsx?|jsx?)$").unwrap());
static LAYOUT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/_layout\.(tsx?|jsx?)$").unwrap());
static PAGE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/page\.(tsx?|jsx?)$").unwrap());

/// Converte um path dentro de `app/` na URL da rota Expo Router, ou None:
/// pula `.d.ts`, layouts (`_layout.*`, qualquer `_*`), especiais `+*`
/// (exceto `+api`); `x+api.ts` → `/x`; route groups `(tabs)` removidos;
/// `/index` final vira `/`.
pub fn expo_file_to_route_url(file_path: &str) -> Option<String> {
    let normalized = file_path.replace('\\', "/");

    if DTS_RE.is_match(&normalized) {
        return None;
    }

    let caps = APP_FILE_RE.captures(&normalized)?;
    let segments = &caps[1];
    let file_name = segments.rsplit('/').next().unwrap_or("");

    if file_name.starts_with('_') {
        return None;
    }
    if file_name.starts_with('+') && !file_name.starts_with("+api") {
        return None;
    }

    // Expo API routes: users+api.ts → /users
    if let Some(api_segments) = file_name
        .ends_with("+api")
        .then(|| segments.strip_suffix("+api").unwrap_or(segments))
    {
        let route = format!("/{}", strip_route_groups(api_segments));
        return Some(strip_index(&route));
    }

    let route = format!("/{}", strip_route_groups(segments));
    Some(strip_index(&route))
}

fn strip_route_groups(path: &str) -> String {
    ROUTE_GROUP_RE.replace_all(path, "").into_owned()
}

fn strip_index(route: &str) -> String {
    if route == "/index" {
        return "/".to_string();
    }
    let stripped = route.strip_suffix("/index").unwrap_or(route);
    if stripped.is_empty() {
        "/".to_string()
    } else {
        stripped.to_string()
    }
}

/// Desambiguação de roots `app/` (verbatim do oráculo): um root com
/// `_layout.*` é Expo, com `page.*` é Next.js, e Next.js VENCE o empate.
/// Retorna os paths (originais) que pertencem a roots Expo — só esses podem
/// virar rotas Expo. O root é o prefixo até o ÚLTIMO `app/` do path.
pub fn expo_app_paths(all_paths: &[String]) -> HashSet<String> {
    let mut expo_roots: HashSet<String> = HashSet::new();
    let mut nextjs_roots: HashSet<String> = HashSet::new();
    for p in all_paths {
        let norm = p.replace('\\', "/");
        let Some(app_idx) = norm.rfind("app/") else {
            continue;
        };
        let root = &norm[..app_idx + 4];
        if LAYOUT_RE.is_match(&norm) {
            expo_roots.insert(root.to_string());
        }
        if PAGE_RE.is_match(&norm) {
            nextjs_roots.insert(root.to_string());
        }
    }
    for root in &nextjs_roots {
        expo_roots.remove(root);
    }

    let mut result = HashSet::new();
    if !expo_roots.is_empty() {
        for p in all_paths {
            let norm = p.replace('\\', "/");
            if let Some(app_idx) = norm.rfind("app/") {
                if expo_roots.contains(&norm[..app_idx + 4]) {
                    result.insert(p.clone());
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valores de referência extraídos DO ORÁCULO (dist compilado de
    // route-extractors/expo.ts + snippet verbatim de routes.ts:174-193)
    // via node, SP7 T1.

    #[test]
    fn expo_file_to_route_url_matches_oracle() {
        let cases: &[(&str, Option<&str>)] = &[
            ("app/index.tsx", Some("/")),
            ("app/home.tsx", Some("/home")),
            ("app/(tabs)/home.tsx", Some("/home")),
            ("app/(tabs)/index.tsx", Some("/")),
            ("app/(tabs)/settings/index.tsx", Some("/settings")),
            ("app/users/[id].tsx", Some("/users/[id]")),
            ("app/_layout.tsx", None),
            ("app/settings/_layout.tsx", None),
            ("app/+not-found.tsx", None),
            ("app/+html.tsx", None),
            ("app/users+api.ts", Some("/users")),
            ("app/api/items+api.ts", Some("/api/items")),
            ("app/index+api.ts", Some("/")),
            ("app/foo.d.ts", None),
            ("app/foo.d.tsx", None),
            ("src/app/screen.tsx", Some("/screen")),
            ("app/deep/index.jsx", Some("/deep")),
            ("app/a/(g)/b.jsx", Some("/a/b")),
            ("webapp/screen.tsx", Some("/screen")),
            (r"app\win\screen.tsx", Some("/win/screen")),
            ("components/button.tsx", None),
            ("app/styles.css", None),
        ];
        for (path, expected) in cases {
            assert_eq!(
                expo_file_to_route_url(path).as_deref(),
                *expected,
                "path={path:?}"
            );
        }
    }

    fn paths(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn sorted(set: HashSet<String>) -> Vec<String> {
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn expo_app_paths_matches_oracle() {
        // (nome, paths de entrada, paths Expo esperados — ordenados)
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "pure-expo",
                &[
                    "app/_layout.tsx",
                    "app/index.tsx",
                    "app/users/[id].tsx",
                    "lib/util.ts",
                ],
                &["app/_layout.tsx", "app/index.tsx", "app/users/[id].tsx"],
            ),
            (
                "pure-nextjs",
                &["app/page.tsx", "app/api/x/route.ts", "app/about/page.tsx"],
                &[],
            ),
            (
                "both-markers-nextjs-wins",
                &["app/_layout.tsx", "app/page.tsx", "app/home.tsx"],
                &[],
            ),
            (
                "monorepo",
                &[
                    "apps/mobile/app/_layout.tsx",
                    "apps/mobile/app/home.tsx",
                    "apps/web/app/page.tsx",
                    "apps/web/app/api/r/route.ts",
                    "packages/shared/index.ts",
                ],
                &["apps/mobile/app/_layout.tsx", "apps/mobile/app/home.tsx"],
            ),
            (
                "nested-app-lastIndexOf",
                &[
                    "foo/app/bar/app/_layout.tsx",
                    "foo/app/bar/app/home.tsx",
                    "foo/app/other.tsx",
                ],
                &["foo/app/bar/app/_layout.tsx", "foo/app/bar/app/home.tsx"],
            ),
            (
                "layout-jsx",
                &["app/_layout.jsx", "app/screen.jsx"],
                &["app/_layout.jsx", "app/screen.jsx"],
            ),
            ("no-markers", &["app/home.tsx", "app/about.tsx"], &[]),
        ];
        for (name, input, expected) in cases {
            assert_eq!(
                sorted(expo_app_paths(&paths(input))),
                paths(expected),
                "case={name}"
            );
        }
    }
}
