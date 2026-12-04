pub mod ai_edits;
pub mod analysis;
pub mod appearance;
pub mod assistant;
pub mod batch;
pub mod bridge;
pub mod calendar_date;
pub mod codex;
pub mod conversation;
pub mod edit_templates;
pub mod edits;
pub mod export;
pub mod finance_tables;
pub mod live;
pub mod model;
pub mod normal_instructions;
pub mod observation;
pub mod policy;
pub mod preferred_moves;
pub mod quick_search;
pub mod ratings;
pub mod report_tasks;
pub mod scouting;
mod shortlist_disk;
pub mod shortlist_files;
pub mod shortlist_workspace;
pub mod staff;
pub mod staff_bridge;
pub mod staff_edits;
pub mod staff_fields;
pub mod store;
mod tactic_archive;
pub mod tactic_bridge;
pub mod tactic_composition;
pub mod tactic_file_disk;
pub mod tactic_files;
pub mod tactic_journal;
pub mod tactic_shape;
pub mod tactics;
pub mod workspace_tools;

pub use analysis::{analyze, player_detail, Analysis, Formation, PlayerDetail};
pub use model::{
    demo_snapshot, parse_snapshot, ClubFinances, Player, PlayerContract, Snapshot, Source,
};
pub use store::Store;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("Veri dosyası okunamadı: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Yerel veritabanı işlemi tamamlanamadı: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Yerel işlem tamamlanamadı: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
