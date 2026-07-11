//! Scoring de entry points (SP6 Task 4) — porte do `entry-point-scoring.ts`.
//!
//! score = (callees/(callers+1)) × export(2.0) × name(1.5 | 0.3) — os padrões
//! UNIVERSAIS do oráculo, sem crate de regex (são prefixo/sufixo/case
//! triviais). Divergências conscientes registradas: sem framework-detection
//! por path e sem padrões por linguagem dos providers (multiplicadores 1.0)
//! — superfícies do oráculo fora do escopo SP6.

/// `handle[A-Z]`-style: prefixo seguido de maiúscula.
fn prefix_then_upper(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_uppercase())
}

fn eq_ignore_case_any(name: &str, options: &[&str]) -> bool {
    options.iter().any(|o| name.eq_ignore_ascii_case(o))
}

fn starts_ignore_case_any(name: &str, prefixes: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    prefixes.iter().any(|p| lower.starts_with(p))
}

/// Padrões UNIVERSAIS de entry point do oráculo.
pub fn matches_entry_pattern(name: &str) -> bool {
    eq_ignore_case_any(
        name,
        &[
            "main",
            "init",
            "bootstrap",
            "start",
            "run",
            "setup",
            "configure",
        ],
    ) || prefix_then_upper(name, "handle")
        || prefix_then_upper(name, "on")
        || name.ends_with("Handler")
        || name.ends_with("Controller")
        || prefix_then_upper(name, "process")
        || prefix_then_upper(name, "execute")
        || prefix_then_upper(name, "perform")
        || prefix_then_upper(name, "dispatch")
        || prefix_then_upper(name, "trigger")
        || prefix_then_upper(name, "fire")
        || prefix_then_upper(name, "emit")
}

/// UTILITY_PATTERNS do oráculo (penalizados com 0.3).
pub fn matches_utility_pattern(name: &str) -> bool {
    [
        "get", "set", "is", "has", "can", "should", "will", "did", "to", "from",
    ]
    .iter()
    .any(|p| prefix_then_upper(name, p))
        || name.starts_with('_')
        || starts_ignore_case_any(
            name,
            &[
                "format",
                "parse",
                "validate",
                "convert",
                "transform",
                "encode",
                "decode",
                "serialize",
                "deserialize",
                "clone",
                "copy",
                "deep",
                "merge",
                "extend",
                "assign",
                "filter",
                "map",
                "reduce",
                "sort",
                "find",
            ],
        )
        || eq_ignore_case_any(name, &["log", "debug", "error", "warn", "info"])
        || name.ends_with("Helper")
        || name.ends_with("Util")
        || name.ends_with("Utils")
        || eq_ignore_case_any(name, &["util", "utils", "helper", "helpers"])
}

/// `score = base × export × name` (framework = 1.0, divergência registrada).
pub fn entry_point_score(
    name: &str,
    is_exported: bool,
    caller_count: usize,
    callee_count: usize,
) -> f64 {
    if callee_count == 0 {
        return 0.0;
    }
    let base = callee_count as f64 / (caller_count as f64 + 1.0);
    let export_multiplier = if is_exported { 2.0 } else { 1.0 };
    let name_multiplier = if matches_utility_pattern(name) {
        0.3
    } else if matches_entry_pattern(name) {
        1.5
    } else {
        1.0
    };
    base * export_multiplier * name_multiplier
}

/// `isTestFile` do oráculo (a lista completa de padrões de substring).
pub fn is_test_file(file_path: &str) -> bool {
    let p = file_path.to_ascii_lowercase().replace('\\', "/");
    p.contains(".test.")
        || p.contains(".spec.")
        || p.contains("__tests__/")
        || p.contains("__mocks__/")
        || p.contains("/test/")
        || p.contains("/tests/")
        || p.contains("/testing/")
        || p.ends_with("_test.py")
        || p.contains("/test_")
        || p.ends_with("_test.go")
        || p.contains("/src/test/")
        || p.ends_with("tests.swift")
        || p.ends_with("test.swift")
        || p.contains("uitests/")
        || p.ends_with("tests.cs")
        || p.ends_with("test.cs")
        || p.contains(".tests/")
        || p.contains(".test/")
        || p.contains(".integrationtests/")
        || p.contains(".unittests/")
        || p.contains("/testproject/")
        || p.ends_with("test.php")
        || p.ends_with("spec.php")
        || p.contains("/tests/feature/")
        || p.contains("/tests/unit/")
        || p.ends_with("_spec.rb")
        || p.ends_with("_test.rb")
        || p.contains("/spec/")
        || p.contains("/test/fixtures/")
    // NOTA de fidelidade: `test_*.py` na RAIZ não casa (o oráculo usa
    // "/test_", que exige diretório) — replicado como está.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_patterns() {
        for n in [
            "main",
            "Init",
            "handleLogin",
            "onClick",
            "RequestHandler",
            "UserController",
            "processPayment",
            "dispatchEvent",
            "run",
        ] {
            assert!(matches_entry_pattern(n), "{n}");
        }
        for n in ["handler", "handles", "online", "controller", "processx"] {
            assert!(!matches_entry_pattern(n), "{n}");
        }
    }

    #[test]
    fn utility_patterns() {
        for n in [
            "getName",
            "setValue",
            "isValid",
            "_private",
            "formatDate",
            "parseJson",
            "toString",
            "log",
            "StringHelper",
            "utils",
        ] {
            assert!(matches_utility_pattern(n), "{n}");
        }
        for n in ["gettysburg", "handleLogin", "settle"] {
            assert!(!matches_utility_pattern(n), "{n}");
        }
    }

    #[test]
    fn score_composition() {
        assert_eq!(
            entry_point_score("anything", true, 0, 0),
            0.0,
            "sem callees"
        );
        // base 4/(1+1)=2 × export 2 × entry 1.5 = 6
        let s = entry_point_score("handleLogin", true, 1, 4);
        assert!((s - 6.0).abs() < 1e-12, "{s}");
        // utility: 2 × 1 × 0.3 = 0.6
        let s = entry_point_score("getThing", false, 1, 4);
        assert!((s - 0.6).abs() < 1e-12, "{s}");
    }

    #[test]
    fn test_files() {
        for p in [
            "src/a.test.ts",
            "x/__tests__/y.ts",
            "app/test/z.py",
            "pkg/foo_test.go",
            "spec/thing_spec.rb",
            "src/test_module.py",
        ] {
            assert!(is_test_file(p), "{p}");
        }
        assert!(!is_test_file("src/handlers/run.ts"));
        // fidelidade: test_*.py na RAIZ não casa (o oráculo exige "/test_")
        assert!(!is_test_file("test_module.py"));
    }
}
