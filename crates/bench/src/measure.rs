use std::path::Path;

/// Métricas extraídas da saída de `/usr/bin/time -v`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeMetrics {
    pub wall_secs: f64,
    pub max_rss_bytes: u64,
}

/// Parseia a saída (stderr ou conteúdo de arquivo) de `/usr/bin/time -v`,
/// extraindo o tempo de parede e o pico de RSS.
pub fn parse_time_v(stderr_or_file: &str) -> TimeMetrics {
    let mut wall_secs = 0.0;
    let mut max_rss_bytes = 0;

    for line in stderr_or_file.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Maximum resident set size (kbytes):") {
            if let Ok(kbytes) = rest.trim().parse::<u64>() {
                max_rss_bytes = kbytes * 1024;
            }
        } else if let Some(rest) =
            line.strip_prefix("Elapsed (wall clock) time (h:mm:ss or m:ss):")
        {
            wall_secs = parse_wall_secs(rest.trim());
        }
    }

    TimeMetrics {
        wall_secs,
        max_rss_bytes,
    }
}

/// Converte `m:ss(.ss)` ou `h:mm:ss(.ss)` em segundos totais.
fn parse_wall_secs(s: &str) -> f64 {
    let parts: Vec<&str> = s.split(':').collect();
    match parts.as_slice() {
        [min, sec] => {
            let min: f64 = min.parse().unwrap_or(0.0);
            let sec: f64 = sec.parse().unwrap_or(0.0);
            min * 60.0 + sec
        }
        [h, min, sec] => {
            let h: f64 = h.parse().unwrap_or(0.0);
            let min: f64 = min.parse().unwrap_or(0.0);
            let sec: f64 = sec.parse().unwrap_or(0.0);
            h * 3600.0 + min * 60.0 + sec
        }
        _ => 0.0,
    }
}

/// Soma recursiva e best-effort do tamanho (em bytes) de todos os arquivos
/// sob `path`. Caminho ausente ou erros de leitura resultam em 0 para o
/// subárvore afetada, sem propagar falha.
pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };

    let mut total = 0;
    for entry in entries.flatten() {
        let entry_path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            total += dir_size_bytes(&entry_path);
        } else if metadata.is_file() {
            total += metadata.len();
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\tCommand being timed: \"/bin/echo hi\"\n\
        \tElapsed (wall clock) time (h:mm:ss or m:ss): 0:02.34\n\
        \tMaximum resident set size (kbytes): 1664\n";

    #[test]
    fn parses_rss_and_wall_from_m_ss() {
        let m = parse_time_v(SAMPLE);
        assert_eq!(m.max_rss_bytes, 1664 * 1024);
        assert!((m.wall_secs - 2.34).abs() < 1e-6, "wall={}", m.wall_secs);
    }

    #[test]
    fn parses_wall_from_h_mm_ss() {
        let s = "\tElapsed (wall clock) time (h:mm:ss or m:ss): 1:02:03\n\
                 \tMaximum resident set size (kbytes): 10\n";
        let m = parse_time_v(s);
        assert!((m.wall_secs - 3723.0).abs() < 1e-6, "wall={}", m.wall_secs);
    }

    #[test]
    fn dir_size_of_missing_is_zero() {
        assert_eq!(dir_size_bytes(std::path::Path::new("/nao/existe/xyz")), 0);
    }

    #[test]
    fn dir_size_sums_files() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a"), b"12345").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("sub/b"), b"123").unwrap();
        assert_eq!(dir_size_bytes(d.path()), 8);
    }
}
