use std::io;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SimDataError {
    #[error("Input/output error: {0}")]
    Io(#[from] io::Error),

    #[error("Binary parsing error: {0}")]
    BinRw(#[from] binrw::Error),

    #[error("The stream contains textual XML (the header '<com' or Jazz XML), not binary SimData.")]
    XmlContent { is_combined_xml: bool },

    #[error("Incorrect file signature: expected 'DATA', received {0:?}")]
    InvalidMagic([u8; 4]),

    #[error("Unsupported SimData version: 0x{0:04X}")]
    UnsupportedVersion(u32),

    #[error("Unknown or unsupported data type code: {0}")]
    InvalidDataType(u32),

    #[error("The scheme for offset 0x{0:X} could not be found.")]
    SchemaNotFound(u64),

    #[error("Incorrect index of a table ({table}) or row ({row})")]
    InvalidTableOrRow { table: usize, row: usize },

    #[error("Couldn't determine table by offset 0x{0:X}")]
    TableNotFoundForOffset(u64),

    #[error("Incorrect cell structure in the SimData table: expected {expected}")]
    UnexpectedCellType { expected: &'static str },

    #[error("Invalid UTF-8 string at offset 0x{offset:X}: {source}")]
    InvalidUtf8 {
        offset: u64,
        source: std::string::FromUtf8Error,
    }
}

pub type Result<T> = std::result::Result<T, SimDataError>;