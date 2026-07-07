//! Pipeline de ingestão do cartoengram: scan → structure → parse → build.

mod languages;
mod parse;
mod scan;
mod structure;
mod build;
mod pipeline;

pub use languages::{Lang, LangBundle};
pub use parse::{extract_facts, parse_files, CallFact, DefFact, FileFacts, ParseOutput};
pub use scan::{scan, ScanOutput, ScannedFile};
pub use structure::build_structure;
pub use build::{build_graph, BuildCounters};
pub use pipeline::{analyze, AnalyzeOptions, AnalyzeReport, PhaseMs};
