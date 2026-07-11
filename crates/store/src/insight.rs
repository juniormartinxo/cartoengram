//! Rows da fase de insight (SP6): Community/Process + MEMBER_OF/
//! STEP_IN_PROCESS — canal paralelo do persist (mesmo padrão do
//! CodeEmbedding da SP5). Os tipos são independentes do crate insight
//! (o CLI converte NodeId→uid); as colunas espelham o DDL do SP2 e as
//! propriedades que o oráculo grava (reason `leiden-algorithm` /
//! `trace-detection`, confidence 1.0, `step` REAL nos steps).

#[derive(Debug, Clone)]
pub struct CommunityNodeRow {
    pub id: String,
    pub heuristic_label: String,
    pub cohesion: f64,
    pub symbol_count: u32,
}

#[derive(Debug, Clone)]
pub struct ProcessNodeRow {
    pub id: String,
    pub heuristic_label: String,
    pub process_type: String,
    pub step_count: u32,
    pub communities: Vec<String>,
    pub entry_point_id: String,
    pub terminal_id: String,
}

#[derive(Debug, Default)]
pub struct InsightRows {
    pub communities: Vec<CommunityNodeRow>,
    pub processes: Vec<ProcessNodeRow>,
    /// (uid do símbolo membro, id da community).
    pub member_of: Vec<(String, String)>,
    /// (uid do símbolo, id do process, step 1-indexed).
    pub steps: Vec<(String, String, u32)>,
}

impl InsightRows {
    pub fn is_empty(&self) -> bool {
        self.communities.is_empty() && self.processes.is_empty()
    }
}
