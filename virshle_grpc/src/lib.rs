// Virshle daemon http Rest API
pub mod server;
pub mod vm_methods;

pub use route::{
    vm_service_client::VmServiceClient,
    vm_service_server::{VmService, VmServiceServer},
};

pub mod route {
    use serde::{Deserialize, Serialize};
    use strum::EnumIter;
    use strum::{EnumString, IntoEnumIterator};

    tonic::include_proto!("virshle");
}

#[cfg(test)]
mod test {
    use super::*;
    use miette::Result;

    #[test]
    pub fn main() -> Result<()> {
        Ok(())
    }
}
