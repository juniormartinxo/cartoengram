//! Pipeline de ingestão do cartoengram: scan → structure → parse → build.

mod build;
mod imports;
mod languages;
mod parse;
mod pipeline;
mod resolve;
mod scan;
mod scopes;
mod structure;

pub use build::{BuildCounters, build_graph};
pub use imports::finalize::{ImportGraphOutput, finalize_imports};
pub use imports::paths::{FileSetIndex, PathResolution, resolve_import_path};
pub use languages::{Lang, LangBundle};
pub use parse::{
    DefFact, FileFacts, ImplBlock, ImportFact, ImportKind, ImportedName, ParseOutput, RefKind,
    RefSite, ScopeFact, extract_facts, parse_files,
};
pub use pipeline::{AnalyzeOptions, AnalyzeReport, PhaseMs, analyze};
pub use resolve::dispatch::{ArityCompat, DispatchIndex, MemberLookup};
pub use resolve::free_calls::{
    FreeCallEdge, FreeCallsOutput, REASON_LOCAL_CALL, resolve_free_calls,
};
pub use resolve::heritage::{
    HERITAGE_CONFIDENCE, HeritageOutput, REASON_INHERITS, ResolvedEdge, SiteId, resolve_heritage,
};
pub use resolve::receiver_calls::{
    ACCESSES_CONFIDENCE, CALLS_CONFIDENCE, CallerId, REASON_GLOBAL, REASON_IMPORT_RESOLVED,
    REASON_INTERFACE_DISPATCH, REASON_READ, REASON_WRITE, ReceiverCallsOutput, ReceiverEdge,
    RefSiteId, resolve_receiver_calls,
};
pub use scan::{ScanOutput, ScannedFile, scan};
pub use scopes::{
    Binding, BindingOrigin, BindingTarget, CallerAnchor, LookupHit, ScopeId, ScopeKind, ScopeTree,
};
pub use structure::build_structure;
