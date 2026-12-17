// #![allow(unused_imports)]
#![allow(unused_variables)]
#![allow(unused_must_use)]

mod grpc;
pub use grpc::{Node, Peer};

pub mod utils;

pub mod disk;

/// Interact with host network configuration.
pub mod network;
pub use network::dhcp::KeaDhcp;

/// Interact with cloud hypervisor processes and API.
pub mod hypervisor;
pub use hypervisor::{
    vm::{Vm, VmInfo, VmTable, VmTemplate},
    vmm::VmState,
};

pub mod config;
pub use config::{Account, Config};

pub mod exec;

// Stores vm definitions in sqlite database
pub mod database;
