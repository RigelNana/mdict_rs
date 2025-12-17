//! Core MDX/MDD parsing module
//!
//! This module handles parsing of MDict dictionary files

pub mod compression;
pub mod crypto;
pub mod index_builder;
pub mod mdd_parser;
pub mod mdx_parser;

pub use index_builder::IndexBuilder;
pub use mdx_parser::{MdxDictionary, MdxHeader};
