// Virshle daemon http Rest API

use serde::{Deserialize, Serialize};
use strum::EnumIter;
use strum::{EnumString, IntoEnumIterator};

tonic::include_proto!("virshle");

pub mod server;

pub use vm_service_client::VmServiceClient;
pub use vm_service_server::{VmService, VmServiceServer};
