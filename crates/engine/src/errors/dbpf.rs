use std::io;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbpfError {
    #[error("Input/output error: {0}")]
    Io(#[from] io::Error),

    #[error("Binary parsing error: {0}")]
    BinRw(#[from] binrw::Error),

    #[error("Unsupported version of the DBPF package: {major}.{minor}")]
    UnsupportedVersion { major: u32, minor: u32 },

    #[error("The resource was not found in the package.")]
    ResourceNotFound,

    #[error("It is impossible to read the deleted resource.")]
    DeletedResource,

    #[error("Unknown compression type: 0x{0:04X}")]
    UnknownCompression(u16),

    #[error("Corrupted data during internal unpacking: {0}")]
    InvalidRefPack(&'static str),
}

pub type Result<T> = std::result::Result<T, DbpfError>;