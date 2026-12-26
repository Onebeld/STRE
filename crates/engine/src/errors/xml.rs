use std::io;
use thiserror::Error;
use crate::errors::database::DbError;

#[derive(Debug, Error)]
pub enum XmlProcessError {
    #[error("Input/Output error: {0}")]
    Io(#[from] io::Error),

    #[error("XML parsing error: {0}")]
    Xml(#[from] quick_xml::Error),

    #[error("XML attribute decoding error: {0}")]
    Attr(#[from] quick_xml::events::attributes::AttrError),

    #[error("Database error: {0}")]
    Db(#[from] DbError),

    #[error("No shared node <g> found with key x='{0}'")]
    MissingSharedNode(String),

    #[error("The <I>/<M> tuning element is missing the required attribute '{0}'")]
    MissingTuningAttribute(&'static str),

    #[error("Invalid XML comment at byte offset {0} (contains '--' or ends with '-')")]
    InvalidXmlComment(usize),

    #[error("Empty XML document")]
    EmptyDocument,

    #[error("Maximum recursion depth exceeded while resolving shared XML nodes")]
    RecursionLimitExceeded,
}

pub type Result<T> = std::result::Result<T, XmlProcessError>;
