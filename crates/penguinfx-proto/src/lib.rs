//! PenguinFX protocol encoding/decoding for OIDB, SSO and message payloads.
//!
//! The implementation is split by protocol domain; everything is re-exported at
//! the crate root so call sites keep using `penguinfx_proto::<item>`.

mod actions;
mod faces;
mod group;
mod group_files;
mod history;
mod media;
mod message;
mod oidb;
mod private_files;
mod push;
mod social;
mod wire;

pub use actions::*;
pub use faces::*;
pub use group::*;
pub use group_files::*;
pub use history::*;
pub use media::*;
pub use message::*;
pub use oidb::*;
pub use private_files::*;
pub use push::*;
pub use social::*;
pub(crate) use wire::*;

#[cfg(test)]
mod tests;
