use std::path::PathBuf;

/// Um repositório do corpus de benchmark.
#[derive(Debug, Clone)]
pub struct Repo {
    pub name: &'static str,
    pub path: PathBuf,
}

const REPO_NAMES: [&str; 5] = ["GitNexus", "zellij", "d3", "echarts", "claude-code"];

/// Os 5 repositórios padrão do corpus, resolvidos em `~/apps/community/<name>`.
pub fn default_corpus() -> Vec<Repo> {
    let home = std::env::var("HOME").unwrap_or_default();
    REPO_NAMES
        .iter()
        .map(|&name| Repo {
            name,
            path: PathBuf::from(&home).join("apps/community").join(name),
        })
        .collect()
}

/// Subconjunto do corpus padrão filtrado por nome (via `--repos`).
pub fn resolve(names: &[String]) -> Vec<Repo> {
    default_corpus()
        .into_iter()
        .filter(|r| names.iter().any(|n| n == r.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_corpus_has_five_named_repos() {
        let c = default_corpus();
        assert_eq!(c.len(), 5);
        let names: Vec<_> = c.iter().map(|r| r.name).collect();
        for n in ["GitNexus", "zellij", "d3", "echarts", "claude-code"] {
            assert!(names.contains(&n), "faltou {n}");
        }
        // paths terminam em community/<name>
        assert!(
            c[0].path.ends_with("community/GitNexus")
                || c.iter().any(|r| r.path.ends_with("community/GitNexus"))
        );
    }

    #[test]
    fn resolve_filters_subset() {
        let c = resolve(&["d3".to_string(), "zellij".to_string()]);
        assert_eq!(c.len(), 2);
    }
}
