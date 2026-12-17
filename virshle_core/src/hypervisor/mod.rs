/*
 * Cloud hypervisor compatibility layer
 * https://levelup.gitconnected.com/learning-rust-http-via-unix-socket-fee3241b4340
 */

mod rand;
pub mod vm;

pub mod vmm;

pub use vm::{InitData, UserData};
pub use vm::{Vm, VmData, VmInfo, VmTable};
pub use vmm::{VmInfoResponse, VmState};
