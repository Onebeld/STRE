use std::io;
use thiserror::Error;
use crate::errors::dbpf::DbpfError;
use crate::errors::tuning::TuningError;
use crate::errors::xml::XmlProcessError;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("Input/Output error: {0}")]
    Io(#[from] io::Error),

    #[error("STBL Binary Parsing error: {0}")]
    BinRw(#[from] binrw::Error),

    #[error("DBPF package error: {0}")]
    Package(#[from] DbpfError),

    #[error("Tuning extraction error: {0}")]
    Tuning(#[source] Box<TuningError>),

    #[error("XML processing error: {0}")]
    Xml(#[source] Box<XmlProcessError>),

    #[error("DuckDB Database error: {0}")]
    DuckDb(#[from] duckdb::Error),

    #[error("Failed to build Arrow record batch: {0}")]
    Arrow(#[from] duckdb::arrow::error::ArrowError),

    #[error("Incorrect STBL signature (expected 'STBL')")]
    InvalidStblMagic,

    #[error("Unsupported STBL version: {0}")]
    UnsupportedStblVersion(u16),

    #[error("Incorrect decimal identifier for attribute 's': {0}")]
    InvalidTuningInstance(String),

    #[error("Overflow of the instance_types directory: more than 256 unique values for UTINYINT (u8), last: '{0}'")]
    InstanceTypeOverflow(String),

    #[error("Overflow of the class_names directory: more than 65536 unique values for USMALLINT (u16), last: '{0}'")]
    ClassNameOverflow(String),

    #[error("Overflow of the packages directory: more than 65536 unique values for batch u16, last: '{0}'")]
    PackageOverflow(String),

    #[error("Unknown table name: '{0}'")]
    UnknownTableName(String),
}

impl From<TuningError> for DbError {
    fn from(err: TuningError) -> Self {
        Self::Tuning(Box::new(err))
    }
}

impl From<XmlProcessError> for DbError {
    fn from(err: XmlProcessError) -> Self {
        Self::Xml(Box::new(err))
    }
}

pub type Result<T> = std::result::Result<T, DbError>;
