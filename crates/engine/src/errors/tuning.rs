use std::io;
use thiserror::Error;
use crate::errors::database::DbError;
use crate::errors::sim_data::SimDataError;

#[derive(Debug, Error)]
pub enum TuningError {
    #[error("Input/Output error: {0}")]
    Io(#[from] io::Error),

    #[error("Error reading the SimData structure: {0}")]
    SimData(#[from] SimDataError),

    #[error("Indexing error in the database: {0}")]
    Db(#[from] DbError),

    #[error("Mandatory BinaryTuning tables are missing (minimum 6 tables expected, found {0})")]
    InsufficientTables(usize),

    #[error("Invalid XML comment at byte offset {0} (contains '--' or ends with '-')")]
    InvalidXmlComment(usize),

    #[error("Incorrect TGI string format: '{0}' (expected 'TTTTTTTT_GGGGGGGG_IIIIIIIIIIIIIIII')")]
    InvalidTgiFormat(String),

    #[error("The 'name' attribute is missing in the Jazz XML root element.")]
    MissingJazzRootName,

    #[error("Shared node <g> with x='{0}' not found in binary CombinedTuning")]
    MissingBinarySharedNode(u32),

    #[error("Corrupted or out-of-bounds offset in binary tuning data")]
    OutOfBounds,

    #[error("Maximum recursion depth exceeded in binary tuning tree")]
    RecursionLimitExceeded,
}

pub type Result<T> = std::result::Result<T, TuningError>;
