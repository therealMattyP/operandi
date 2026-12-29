// SPDX-License-Identifier: MIT
// Part of the Operandi kit SDK; see LICENSE in this crate and LICENSE-SDK.

//! Shared vocabulary for the API 4 host, worker and SDK.

pub mod abi;
pub mod capability;
pub mod event;
pub mod fixture;
pub mod identity;
pub mod interaction;
pub mod mesh_packet;
pub mod tool_event;
pub mod value;

/// The manifest version that opts into the worker contract.
pub const MANIFEST_API: u32 = 4;
