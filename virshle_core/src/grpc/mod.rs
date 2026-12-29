// Virshle daemon http Rest API
mod algorithms;
pub mod connect;
pub mod node;
pub mod peer;
pub mod vm;

pub use node::Node;
pub use peer::Peer;

use quinn::rustls::pki_types::{
    CertificateDer,
    pem::{PemObject, SectionKind},
};
use radicle_crypto::PublicKeyBytes;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

// Error
use miette::Result;
use tracing::trace;
use virshle_error::{LibError, VirshleError};

#[derive(Default, Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
pub enum PeerConnectionState {
    /// Uninitialized: Connection not established.
    #[default]
    Unreachable,
    Up,

    /// Success: Connection established and daemon is up!
    DaemonUp,
    // Error
    DaemonDown,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
pub enum VmConnectionState {
    /// Unknown network reason.
    #[default]
    Unreachable,

    SocketNotFound,
    /// Uninitialized: Connection not established.
    DaemonDown,
    /// Success: Connection established and daemon is up!
    Up,

    SshSocketNotFound,
    SshError,
}

/// PubKey to human readable string.
/// See radicle/heartwood crates for indepth functionning.
pub fn did(key: &Vec<u8>) -> Result<String, VirshleError> {
    let mut radicle = key.clone();
    radicle.truncate(32);
    let bytes: [u8; 32] = radicle.try_into().unwrap();
    let rad_key = radicle_crypto::PublicKey::from(PublicKeyBytes::from(bytes));
    let did = rad_key.to_human();
    Ok(did)
}
/// Get certificate from system path or raw string.
/// Generated a certificate from private_key with:
/// ```sh
/// openssl req -x509 -key ./privkey.pem -noenc
/// ````
pub fn get_certificate(key_or_path: &str) -> Result<Vec<u8>, VirshleError> {
    let mut key_or_path: String = key_or_path.to_string();

    let path = PathBuf::from(&key_or_path);
    if path.try_exists()? {
        // Reads the certificate at the given path.
        #[cfg(not(debug_assertions))]
        let mut origin = PathBuf::from("");
        #[cfg(debug_assertions)]
        let mut origin = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        origin.push(&path);
        origin = origin.as_path().canonicalize()?;

        trace!("Reading certificate at path: {:#?}.", origin);

        key_or_path = std::fs::read_to_string(origin)?;
    }

    let key = pem::parse(key_or_path).unwrap().into_contents();
    match CertificateDer::from_pem(SectionKind::Certificate, key.clone()) {
        Some(_) => Ok(key),
        None => {
            let err = LibError::builder()
                .msg("Couldn't parse certificate")
                .help("")
                .build();
            return Err(err.into());
        }
    }
}
