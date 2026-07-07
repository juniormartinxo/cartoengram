/// Os 37 labels de nó do schema GitNexus (baseline do sucessor — spec §5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum NodeLabel {
    Project,
    Package,
    Module,
    Folder,
    File,
    Class,
    Function,
    Method,
    Variable,
    Interface,
    Enum,
    Decorator,
    Import,
    Type,
    CodeElement,
    Community,
    Process,
    Struct,
    Macro,
    Typedef,
    Union,
    Namespace,
    Trait,
    Impl,
    TypeAlias,
    Const,
    Static,
    Property,
    Record,
    Delegate,
    Annotation,
    Constructor,
    Template,
    Section,
    Route,
    Tool,
    BasicBlock,
}

impl NodeLabel {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeLabel::Project => "Project",
            NodeLabel::Package => "Package",
            NodeLabel::Module => "Module",
            NodeLabel::Folder => "Folder",
            NodeLabel::File => "File",
            NodeLabel::Class => "Class",
            NodeLabel::Function => "Function",
            NodeLabel::Method => "Method",
            NodeLabel::Variable => "Variable",
            NodeLabel::Interface => "Interface",
            NodeLabel::Enum => "Enum",
            NodeLabel::Decorator => "Decorator",
            NodeLabel::Import => "Import",
            NodeLabel::Type => "Type",
            NodeLabel::CodeElement => "CodeElement",
            NodeLabel::Community => "Community",
            NodeLabel::Process => "Process",
            NodeLabel::Struct => "Struct",
            NodeLabel::Macro => "Macro",
            NodeLabel::Typedef => "Typedef",
            NodeLabel::Union => "Union",
            NodeLabel::Namespace => "Namespace",
            NodeLabel::Trait => "Trait",
            NodeLabel::Impl => "Impl",
            NodeLabel::TypeAlias => "TypeAlias",
            NodeLabel::Const => "Const",
            NodeLabel::Static => "Static",
            NodeLabel::Property => "Property",
            NodeLabel::Record => "Record",
            NodeLabel::Delegate => "Delegate",
            NodeLabel::Annotation => "Annotation",
            NodeLabel::Constructor => "Constructor",
            NodeLabel::Template => "Template",
            NodeLabel::Section => "Section",
            NodeLabel::Route => "Route",
            NodeLabel::Tool => "Tool",
            NodeLabel::BasicBlock => "BasicBlock",
        }
    }
}

/// Os 33 tipos de aresta do schema GitNexus (spec §5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum EdgeType {
    Contains,
    Calls,
    Inherits,
    MethodOverrides,
    MethodImplements,
    Imports,
    Uses,
    Defines,
    Decorates,
    Implements,
    Extends,
    HasMethod,
    HasProperty,
    Accesses,
    MemberOf,
    StepInProcess,
    HandlesRoute,
    Fetches,
    HandlesTool,
    EntryPointOf,
    Wraps,
    Queries,
    Injects,
    BindsEventHandler,
    EmitsEvent,
    Cfg,
    ReachingDef,
    Tainted,
    Sanitizes,
    TaintPath,
    Cdg,
    PostDominate,
    CallSummary,
}

impl EdgeType {
    pub const COUNT: usize = 33;

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EdgeType::Contains => "CONTAINS",
            EdgeType::Calls => "CALLS",
            EdgeType::Inherits => "INHERITS",
            EdgeType::MethodOverrides => "METHOD_OVERRIDES",
            EdgeType::MethodImplements => "METHOD_IMPLEMENTS",
            EdgeType::Imports => "IMPORTS",
            EdgeType::Uses => "USES",
            EdgeType::Defines => "DEFINES",
            EdgeType::Decorates => "DECORATES",
            EdgeType::Implements => "IMPLEMENTS",
            EdgeType::Extends => "EXTENDS",
            EdgeType::HasMethod => "HAS_METHOD",
            EdgeType::HasProperty => "HAS_PROPERTY",
            EdgeType::Accesses => "ACCESSES",
            EdgeType::MemberOf => "MEMBER_OF",
            EdgeType::StepInProcess => "STEP_IN_PROCESS",
            EdgeType::HandlesRoute => "HANDLES_ROUTE",
            EdgeType::Fetches => "FETCHES",
            EdgeType::HandlesTool => "HANDLES_TOOL",
            EdgeType::EntryPointOf => "ENTRY_POINT_OF",
            EdgeType::Wraps => "WRAPS",
            EdgeType::Queries => "QUERIES",
            EdgeType::Injects => "INJECTS",
            EdgeType::BindsEventHandler => "BINDS_EVENT_HANDLER",
            EdgeType::EmitsEvent => "EMITS_EVENT",
            EdgeType::Cfg => "CFG",
            EdgeType::ReachingDef => "REACHING_DEF",
            EdgeType::Tainted => "TAINTED",
            EdgeType::Sanitizes => "SANITIZES",
            EdgeType::TaintPath => "TAINT_PATH",
            EdgeType::Cdg => "CDG",
            EdgeType::PostDominate => "POST_DOMINATE",
            EdgeType::CallSummary => "CALL_SUMMARY",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn labels_roundtrip_as_str() {
        assert_eq!(NodeLabel::Function.as_str(), "Function");
        assert_eq!(NodeLabel::BasicBlock.as_str(), "BasicBlock");
        assert_eq!(NodeLabel::Folder.as_str(), "Folder");
    }

    #[test]
    fn edge_types_have_dense_indices() {
        assert_eq!(EdgeType::COUNT, 33);
        assert_eq!(EdgeType::Contains.index(), 0);
        assert_eq!(EdgeType::CallSummary.index(), 32);
        assert_eq!(EdgeType::Calls.as_str(), "CALLS");
        assert_eq!(EdgeType::Contains.as_str(), "CONTAINS");
        assert_eq!(EdgeType::Defines.as_str(), "DEFINES");
    }

    #[test]
    fn enums_are_one_byte() {
        assert_eq!(size_of::<NodeLabel>(), 1);
        assert_eq!(size_of::<EdgeType>(), 1);
    }
}
