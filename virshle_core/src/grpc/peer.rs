pub mod info;
// use crate::config::vm::VmTemplate;
use info::PeerInfo;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

// Error
use miette::Result;
use tracing::instrument;
use tracing::trace;
use virshle_error::{LibError, VirshleError, WrapError};

use crate::grpc::vm::VmCrudStruct;

/// A remote virshle virshle node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Peer {
    /// Should be a hostname or a ipv6/ipv4 address.
    pub address: String,
    pub certificate: Vec<u8>,
    /// The peer weight, between 0 and 1 (default to 0.5)
    /// Determines the peer priority for VM creation.
    /// TIPS: If a peer needs to be emptied, set its weight to 0.
    pub weight: f64,
}
impl Default for Peer {
    fn default() -> Self {
        Self {
            address: "default".to_owned(),
            certificate: vec![],
            weight: 0.5,
        }
    }
}

impl Peer {
    /// Convert peer public key into human readable string.
    pub fn did(&self) -> Result<String, VirshleError> {
        let certificate = self.certificate.clone();
        crate::grpc::did(&certificate)
    }
}

#[remoc::rtc::remote(tracing)]
pub trait PeerMethods {
    /// Ping node (Test if node is up)
    #[tracing(level = "info")]
    async fn ping(&self) -> Result<(), VirshleError>;
    /// Return information on node resource usage.
    #[tracing(level = "trace")]
    async fn get_info(&self) -> Result<PeerInfo, VirshleError>;
    async fn vm(&self) -> Result<VmCrudStruct, VirshleError>;
}

impl PeerMethods for Peer {
    #[instrument(ret, skip_all, level = "info")]
    async fn ping(&self) -> Result<(), VirshleError> {
        Ok(())
    }
    #[instrument(ret, skip_all, level = "debug")]
    async fn get_info(&self) -> Result<PeerInfo, VirshleError> {
        let info = PeerInfo::get().await?;
        Ok(info)
    }
    /// Sub-Methods
    async fn vm(&self) -> Result<VmCrudStruct, VirshleError> {
        Ok(VmCrudStruct::default())
    }
}
impl Peer {
    // pub async fn display_vm_template_by_peers(
    //     items: IndexMap<Peer, Vec<VmTemplate>>,
    // ) -> Result<(), VirshleError> {
    //     // Convert vm to pretty printable type
    //     let mut tables: IndexMap<Peer, Vec<VmTemplateTable>> = IndexMap::new();
    //     for (peer, vms) in items {
    //         let mut vms_table: Vec<VmTemplateTable> = vec![];
    //         for vm in vms {
    //             let e = VmTemplateTable::from(&vm)?;
    //             vms_table.push(e);
    //         }
    //         tables.insert(peer, vms_table);
    //     }
    //
    //     // Display vm by nodes with table header
    //     for (peer, table) in tables {
    //         let name = peer.alias.bright_purple().bold().to_string();
    //         let header: String = peer.address.green().bold();
    //         VmTemplateTable::display_w_header(table, &header);
    //     }
    //
    //     Ok(())
    // }
}

pub mod parse {

    use serde::{Deserialize, Serialize};

    // Error
    use miette::Result;
    use virshle_error::VirshleError;

    /// A remote virshle virshle node.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Peer {
        /// Should be a hostname or a ipv6/ipv4 address.
        pub address: String,
        /// Key in DER/PEM format.
        pub certificate: String,
        /// The peer weight, between 0 and 1 (default to 0.5)
        /// Determines the peer priority for VM creation.
        /// TIPS: If a peer needs to be emptied, set its weight to 0.
        weight: Option<f64>,
    }

    impl TryInto<super::Peer> for Peer {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Peer, Self::Error> {
            (&self).try_into()
        }
    }
    impl TryInto<super::Peer> for &Peer {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Peer, Self::Error> {
            let weight = if let Some(e) = self.weight { e } else { 0.5 };
            Ok(super::Peer {
                address: self.address.clone(),
                certificate: Peer::get_certificate("./keys/certificate.pem")?,
                weight,
            })
        }
    }
    impl Peer {
        /// Get certificate from system path or raw string.
        /// Generated a certificate from private_key with:
        /// ```sh
        /// openssl req -x509 -key ./privkey.pem -noenc
        /// ````
        pub fn get_certificate(key_or_path: &str) -> Result<Vec<u8>, VirshleError> {
            crate::grpc::get_certificate(key_or_path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grpc::Node;
    use crate::utils::testing;

    use miette::{IntoDiagnostic, Result};

    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn test_local_peer_methods() -> Result<()> {
        testing::tracer().verbosity(tracing::Level::DEBUG).set()?;

        // Create default node with static keys and cert.
        let node = Node::default();

        // Run RPC server in separate thread.
        let node_clone = node.clone();
        let server_handle =
            tokio::spawn(async move { node_clone.serve().await.into_diagnostic().unwrap() });

        // Test client methods
        let client = node.connect().await?;
        let info = client.get_info().await?;

        // let info = node.get_info().await?;

        // Stop server.
        server_handle.abort();

        Ok(())
    }
}
