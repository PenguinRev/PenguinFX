//! Action implementations grouped by domain.

mod file;
mod friend;
mod group;
mod message;
mod notice;
mod system;

pub(crate) use file::*;
pub(crate) use friend::*;
pub(crate) use group::*;
pub(crate) use message::*;
pub(crate) use notice::*;
pub(crate) use system::*;
