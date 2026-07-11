//! Texto de embedding, chunking e contentHash (spec §5.1).
//!
//! Texto do chunk = cabeçalho `"{kind} {name} — {filePath}\n"` (contexto em
//! TODO chunk) + janela de até 60 linhas do content (overlap 15). O hash é
//! sha256 do TEXTO do chunk — estável a deslocamento de linhas (números de
//! linha não entram no texto), sensível a rename (o cabeçalho muda), que é o
//! comportamento desejado para o reuso incremental.

use sha2::{Digest, Sha256};

pub const CHUNK_LINES: usize = 60;
pub const CHUNK_OVERLAP: usize = 15;

#[derive(Debug, Clone)]
pub struct Chunk {
    pub node_uid: String,
    pub chunk_index: u32,
    pub start_line: u64,
    pub end_line: u64,
    pub text: String,
    pub content_hash: String,
}

/// `id` da linha em `CodeEmbedding`.
pub fn embedding_row_id(node_uid: &str, chunk_index: u32) -> String {
    format!("{node_uid}#{chunk_index}")
}

pub fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

/// Gera os chunks de um nó elegível. `start_line`/`end_line` são o span REAL
/// do nó no arquivo (1-based); `content` é o texto desse span (File = arquivo
/// inteiro, `start_line` = 1).
pub fn chunks_for(
    node_uid: &str,
    kind: &str,
    name: &str,
    file_path: &str,
    start_line: u64,
    content: &str,
) -> Vec<Chunk> {
    let header = format!("{kind} {name} — {file_path}\n");
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return vec![];
    }

    let stride = CHUNK_LINES - CHUNK_OVERLAP;
    let mut chunks = Vec::new();
    let mut window_start = 0usize;
    let mut chunk_index = 0u32;
    loop {
        let window_end = (window_start + CHUNK_LINES).min(lines.len());
        let text = format!("{header}{}", lines[window_start..window_end].join("\n"));
        chunks.push(Chunk {
            node_uid: node_uid.to_string(),
            chunk_index,
            start_line: start_line + window_start as u64,
            end_line: start_line + window_end as u64 - 1,
            content_hash: sha256_hex(&text),
            text,
        });
        if window_end == lines.len() {
            break;
        }
        window_start += stride;
        chunk_index += 1;
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(n: usize) -> String {
        (1..=n)
            .map(|i| format!("line{i}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn short_node_is_single_chunk_with_real_span() {
        let c = chunks_for(
            "Function:a.py:top@7",
            "Function",
            "top",
            "a.py",
            7,
            &body(10),
        );
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].start_line, c[0].end_line), (7, 16));
        assert!(c[0].text.starts_with("Function top — a.py\nline1"));
        assert_eq!(c[0].chunk_index, 0);
    }

    #[test]
    fn long_node_chunks_with_overlap_15() {
        let c = chunks_for("F:f.rs:big@1", "Function", "big", "f.rs", 1, &body(150));
        assert_eq!(
            c.len(),
            3,
            "{:?}",
            c.iter()
                .map(|c| (c.start_line, c.end_line))
                .collect::<Vec<_>>()
        );
        assert_eq!((c[0].start_line, c[0].end_line), (1, 60));
        assert_eq!((c[1].start_line, c[1].end_line), (46, 105));
        assert_eq!((c[2].start_line, c[2].end_line), (91, 150));
        assert!(c[1].text.contains("line46") && c[1].text.contains("line105"));
    }

    #[test]
    fn hash_stable_on_line_shift_sensitive_to_rename() {
        // mesmo texto, span deslocado → MESMO hash (reuso incremental)
        let a = chunks_for("F:x:f@10", "Function", "f", "x.py", 10, &body(5));
        let b = chunks_for("F:x:f@20", "Function", "f", "x.py", 20, &body(5));
        assert_eq!(a[0].content_hash, b[0].content_hash);
        // rename muda o cabeçalho → hash muda
        let c = chunks_for("F:x:g@10", "Function", "g", "x.py", 10, &body(5));
        assert_ne!(a[0].content_hash, c[0].content_hash);
        // conteúdo muda → hash muda
        let d = chunks_for("F:x:f@10", "Function", "f", "x.py", 10, &body(6));
        assert_ne!(a[0].content_hash, d[0].content_hash);
    }

    #[test]
    fn empty_content_yields_no_chunks_and_row_id_format() {
        assert!(chunks_for("F:x:f@1", "Function", "f", "x.py", 1, "").is_empty());
        assert_eq!(
            embedding_row_id("Function:a.py:top@1", 2),
            "Function:a.py:top@1#2"
        );
    }
}
