#![allow(clippy::missing_safety_doc)]

use mimalloc::MiMalloc;

pub mod database;
pub mod dbpf;
pub mod errors;
pub mod scanning;
pub mod utils;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;
