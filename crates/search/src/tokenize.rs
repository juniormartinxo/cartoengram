//! Tokenizer code-aware (spec §5.3): split em não-alfanumérico + fronteiras
//! camelCase + snake_case (via split não-alfanumérico), lowercase, termos com
//! 2..=64 chars. Sem stemming (decisão de brainstorming — identificadores de
//! código não são prosa).

const MIN_TERM: usize = 2;
const MAX_TERM: usize = 64;

/// `"parseGitDiff_hunks2 XMLHttpRequest"` →
/// `["parse","git","diff","hunks2","xml","http","request"]`
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        for part in split_camel(word) {
            let term = part.to_lowercase();
            if (MIN_TERM..=MAX_TERM).contains(&term.chars().count()) {
                out.push(term);
            }
        }
    }
    out
}

/// Fronteiras camelCase: minúscula→maiúscula (`fooBar`) e maiúscula→maiúscula+
/// minúscula (`XMLHttp` → `XML`,`Http`); dígitos ficam colados ao segmento.
fn split_camel(word: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    let mut cuts = vec![0];
    for i in 1..chars.len() {
        let (idx, c) = chars[i];
        let (_, prev) = chars[i - 1];
        let boundary = (c.is_uppercase() && prev.is_lowercase())
            || (c.is_uppercase()
                && prev.is_uppercase()
                && chars.get(i + 1).is_some_and(|(_, n)| n.is_lowercase()));
        if boundary {
            cuts.push(idx);
        }
    }
    cuts.push(word.len());
    cuts.windows(2)
        .map(|w| &word[w[0]..w[1]])
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_camel_snake_and_lowercases() {
        assert_eq!(
            tokenize("parseGitDiff_hunks2"),
            vec!["parse", "git", "diff", "hunks2"]
        );
        assert_eq!(tokenize("XMLHttpRequest"), vec!["xml", "http", "request"]);
        assert_eq!(tokenize("snake_case_name"), vec!["snake", "case", "name"]);
    }

    #[test]
    fn respects_term_length_limits() {
        // termos de 1 char caem fora; 2 chars entram
        assert_eq!(tokenize("a ab x_y"), vec!["ab"]);
        // termo gigante (>64) cai fora
        let big = "z".repeat(65);
        assert!(tokenize(&big).is_empty());
        let ok = "z".repeat(64);
        assert_eq!(tokenize(&ok).len(), 1);
    }

    #[test]
    fn handles_unicode_and_punctuation() {
        assert_eq!(tokenize("função_método"), vec!["função", "método"]);
        assert_eq!(tokenize("a.b(c, d) -> e!"), Vec::<String>::new()); // todos 1-char
        assert_eq!(
            tokenize("re-run: cartoengram"),
            vec!["re", "run", "cartoengram"]
        );
    }
}
