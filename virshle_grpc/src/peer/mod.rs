mod best;
// mod display;
// mod info;
// pub use info::{HostCpu, HostDisk, HostInfo, HostRam, NodeInfo};

use russh::keys::PublicKey;
use serde::{Deserialize, Serialize};

// Error
use miette::Result;
use tracing::trace;
use virshle_error::{LibError, VirshleError, WrapError};

///A declaration of a remote/local virshle daemon virshle nodes (alias and address)
/// to be queried by the cli.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Peer {
    // Should be a hostname
    pub host: String,
    pub public_key: PublicKey,
    pub weight: Option<i32>,
}

impl Peer {
    // Convert peer public key into relatively human readable string.
    // See radicle/heartwood crates for indepth functionning.
    pub fn did(&self) -> Result<String, VirshleError> {
        let bytes: &[u8; 32] = self.public_key.key_data().ed25519().unwrap().as_ref();
        let rad_key = radicle_crypto::PublicKey::from(*bytes);
        let did = rad_key.to_human();
        Ok(did)
    }
}
