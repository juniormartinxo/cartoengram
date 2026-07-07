//! Pipeline de ingestão do cartoengram: scan → structure → parse → build.

mod languages;
mod parse;
mod scan;
// mod structure;  // Task 8
// mod build;      // Task 8
// mod pipeline;   // Task 9

pub use languages::{Lang, LangBundle};
pub use parse::{extract_facts, parse_files, CallFact, DefFact, FileFacts, ParseOutput};
pub use scan::{scan, ScanOutput, ScannedFile};
