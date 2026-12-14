//! The connection's runtime: an actor that owns the socket and the roster,
//! and a supervisor that restarts it after network failures.

mod actor;
pub(crate) mod command;
mod supervisor;

pub(crate) use supervisor::{lock as supervisor_lock, spawn};
