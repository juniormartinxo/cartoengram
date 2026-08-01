//! Porte do caminho de decorator routes do oráculo
//! (`workers/parse-worker.ts:1463-1477` — emissão de `decoratorRoutes` a
//! partir das captures — e `pipeline-phases/routes.ts:251-258` — conversão
//! em entradas do registry com `decorator-<nome>`).
//!
//! DIVERGÊNCIA DA SPEC §4 descoberta na execução (T3): o oráculo NÃO aplica
//! prefixo de `@Controller('x')` em rotas NestJS — `Controller` não está em
//! ROUTE_DECORATOR_NAMES, nenhum código junta esse prefixo, e `handlerName`
//! nunca é populado no caminho tree-sitter (logo decorator routes TS/Python
//! não carregam handlerSymbolId). O contrato de fidelidade (§5) vence a
//! ilustração da spec: portamos o comportamento real.

use super::route_path::{normalize_extracted_route_path, normalize_route_method};
use super::{RouteRegistry, RouteRow};
use crate::pipeline::FileSurface;

/// Nomes de decorator que indicam handler HTTP (NestJS, Flask, FastAPI,
/// Spring) — conjunto exato do oráculo. Os `*Mapping` são Java/Spring (não
/// parseamos), mas ficam pela fidelidade do `replace("Mapping")`.
pub const ROUTE_DECORATOR_NAMES: [&str; 18] = [
    "Get",
    "Post",
    "Put",
    "Delete",
    "Patch",
    "Route",
    "get",
    "post",
    "put",
    "delete",
    "patch",
    "route",
    "RequestMapping",
    "GetMapping",
    "PostMapping",
    "PutMapping",
    "DeleteMapping",
    "PatchMapping",
];

/// Porte de `ExtractedDecoratorRoute` (campos usados pelo nosso escopo).
#[derive(Debug, Clone, PartialEq)]
pub struct DecoratorRoute {
    pub file_path: String,
    pub route_path: String,
    /// Sempre um verbo específico: nome do decorator normalizado, ou GET
    /// quando o nome não mapeia (ex.: `route`/`Route` → GET, como o oráculo).
    pub http_method: String,
    pub decorator_name: String,
    /// Receiver do decorator Python (`router` em `@router.get`) — decide a
    /// participação no prefix joining do FastAPI.
    pub receiver: Option<String>,
    /// Prefixo de `include_router(prefix=...)` aplicado pela agregação
    /// cross-file (`apply_fastapi_prefixes`); None = sem prefixo.
    pub prefix: Option<String>,
    pub line: u32,
}

/// Emite `DecoratorRoute`s a partir das captures cruas (porte de
/// parse-worker.ts:1463-1477): só nomes em ROUTE_DECORATOR_NAMES; path =
/// arg ou vazio; método = nome sem "Mapping" em uppercase se for um dos 5
/// verbos, senão GET.
pub fn decorator_routes(files: &[FileSurface]) -> Vec<DecoratorRoute> {
    let mut out = Vec::new();
    for file in files {
        for d in &file.decorators {
            if !ROUTE_DECORATOR_NAMES.contains(&d.name.as_str()) {
                continue;
            }
            let method = d.name.replace("Mapping", "").to_uppercase();
            let http_method =
                if matches!(method.as_str(), "GET" | "POST" | "PUT" | "DELETE" | "PATCH") {
                    method
                } else {
                    "GET".to_string()
                };
            out.push(DecoratorRoute {
                file_path: file.rel_path.clone(),
                route_path: d.arg.clone().unwrap_or_default(),
                http_method,
                decorator_name: d.name.clone(),
                receiver: d.receiver.clone(),
                prefix: None,
                line: d.line,
            });
        }
    }
    out
}

/// Converte em entradas do registry (porte de routes.ts:251-258): URL =
/// `normalize_extracted_route_path(path, prefix)`, source =
/// `decorator-<nome>`, method normalizado; dedup por identidade com
/// contador (addRoute).
pub fn add_decorator_routes(registry: &mut RouteRegistry, routes: &[DecoratorRoute]) {
    for dr in routes {
        let url = normalize_extracted_route_path(&dr.route_path, dr.prefix.as_deref());
        registry.add(RouteRow {
            url,
            file_path: dr.file_path.clone(),
            method: normalize_route_method(Some(&dr.http_method)),
            // Fidelidade: handlerName nunca é populado no caminho
            // tree-sitter do oráculo — decorator routes não carregam
            // handlerSymbolId (ver docstring do módulo).
            handler_symbol_id: None,
            source: format!("decorator-{}", dr.decorator_name),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Lang;
    use crate::parse::DecoratorCapture;

    fn file(rel_path: &str, lang: Lang, decorators: Vec<DecoratorCapture>) -> FileSurface {
        FileSurface {
            rel_path: rel_path.to_string(),
            lang,
            decorators,
            fetch_calls: Vec::new(),
        }
    }

    fn dec(name: &str, arg: Option<&str>, receiver: Option<&str>, line: u32) -> DecoratorCapture {
        DecoratorCapture {
            name: name.to_string(),
            arg: arg.map(str::to_string),
            receiver: receiver.map(str::to_string),
            line,
            end_line: line,
        }
    }

    fn rows_view(reg: &RouteRegistry) -> Vec<(Option<&str>, &str, &str, &str)> {
        reg.rows()
            .iter()
            .map(|r| {
                (
                    r.method.as_deref(),
                    r.url.as_str(),
                    r.source.as_str(),
                    r.file_path.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn nestjs_controller_prefix_is_not_applied_and_methods_map() {
        // Comportamento REAL do oráculo: @Controller('api') não vira rota
        // nem prefixo; @Get('users') → GET /users; @Post() sem arg → POST /.
        let files = vec![file(
            "src/users.controller.ts",
            Lang::TypeScript,
            vec![
                dec("Controller", Some("api"), None, 1),
                dec("Get", Some("users"), None, 3),
                dec("Post", None, None, 6),
            ],
        )];
        let routes = decorator_routes(&files);
        assert_eq!(
            routes
                .iter()
                .map(|r| (
                    r.decorator_name.as_str(),
                    r.route_path.as_str(),
                    r.http_method.as_str()
                ))
                .collect::<Vec<_>>(),
            vec![("Get", "users", "GET"), ("Post", "", "POST")]
        );

        let mut reg = RouteRegistry::default();
        add_decorator_routes(&mut reg, &routes);
        assert_eq!(
            rows_view(&reg),
            vec![
                (
                    Some("GET"),
                    "/users",
                    "decorator-Get",
                    "src/users.controller.ts"
                ),
                (
                    Some("POST"),
                    "/",
                    "decorator-Post",
                    "src/users.controller.ts"
                ),
            ]
        );
        assert_eq!(reg.duplicate_routes, 0);
    }

    #[test]
    fn flask_and_fastapi_python_decorators() {
        // @app.route → GET (quirk do oráculo: 'ROUTE' não é verbo → GET);
        // @router.get('/items') → GET; receiver preservado p/ o T3-FastAPI.
        let files = vec![file(
            "app.py",
            Lang::Python,
            vec![
                dec("route", Some("/hello"), Some("app"), 1),
                dec("get", Some("/items"), Some("router"), 4),
                dec("staticmethod", None, None, 7),
                dec("tool", None, Some("mcp"), 9),
            ],
        )];
        let routes = decorator_routes(&files);
        assert_eq!(
            routes
                .iter()
                .map(|r| {
                    (
                        r.decorator_name.as_str(),
                        r.route_path.as_str(),
                        r.http_method.as_str(),
                        r.receiver.as_deref(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                ("route", "/hello", "GET", Some("app")),
                ("get", "/items", "GET", Some("router")),
            ]
        );

        let mut reg = RouteRegistry::default();
        add_decorator_routes(&mut reg, &routes);
        assert_eq!(
            rows_view(&reg),
            vec![
                (Some("GET"), "/hello", "decorator-route", "app.py"),
                (Some("GET"), "/items", "decorator-get", "app.py"),
            ]
        );
    }

    #[test]
    fn mapping_names_normalize_like_oracle() {
        // 'GetMapping'.replace('Mapping','').toUpperCase() = GET;
        // 'RequestMapping' → 'REQUEST' não é verbo → GET.
        let files = vec![file(
            "a.ts",
            Lang::TypeScript,
            vec![
                dec("DeleteMapping", Some("/x"), None, 1),
                dec("RequestMapping", Some("/y"), None, 2),
            ],
        )];
        let routes = decorator_routes(&files);
        assert_eq!(
            routes
                .iter()
                .map(|r| r.http_method.as_str())
                .collect::<Vec<_>>(),
            vec!["DELETE", "GET"]
        );
    }

    #[test]
    fn dedup_by_method_url_identity_with_counter() {
        // Mesma identidade (GET /x) em dois arquivos → 1 row + contador;
        // verbos diferentes na mesma URL → 2 nodes (#2289).
        let files = vec![
            file(
                "a.ts",
                Lang::TypeScript,
                vec![dec("Get", Some("x"), None, 1)],
            ),
            file(
                "b.ts",
                Lang::TypeScript,
                vec![
                    dec("Get", Some("x"), None, 1),
                    dec("Post", Some("x"), None, 2),
                ],
            ),
        ];
        let mut reg = RouteRegistry::default();
        add_decorator_routes(&mut reg, &decorator_routes(&files));
        assert_eq!(
            rows_view(&reg),
            vec![
                (Some("GET"), "/x", "decorator-Get", "a.ts"),
                (Some("POST"), "/x", "decorator-Post", "b.ts"),
            ]
        );
        assert_eq!(reg.duplicate_routes, 1);
    }
}
