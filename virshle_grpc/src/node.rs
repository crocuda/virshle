// Keys
use quinn::rustls::pki_types::{
    CertificateDer, PrivateKeyDer,
    pem::{
        PemObject,
        SectionKind::{self},
    },
};
use radicle_crypto::PublicKeyBytes;
use rcgen::{Certificate, CertificateParams, KeyPair, PKCS_ED25519, PublicKeyData};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::{fs, io::Read};

// Error
use miette::Result;
use tracing::trace;
use virshle_error::{LibError, VirshleError, WrapError};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub alias: String,
    /// Key in DER/PEM format.
    pub private_key: Vec<u8>,
    /// Certificate derived from private key in DER/PEM format.
    pub certificate: Vec<u8>,
    pub limits: Option<Limits>,
}
impl Default for Node {
    fn default() -> Self {
        // Generate random key
        let private_key = KeyPair::generate_for(&PKCS_ED25519).unwrap();
        let certificate = CertificateParams::new(vec![])
            .unwrap()
            .self_signed(&private_key)
            .unwrap();
        let limits = Limits::default();
        Node {
            alias: "default".to_owned(),
            private_key: private_key.serialize_der(),
            certificate: certificate.der().iter().map(|e| *e).collect(),
            limits: Some(limits),
        }
    }
}

impl Node {
    /// Return a more convenient struct for key manipulation.
    pub fn private_key(&self) -> Result<KeyPair, VirshleError> {
        let private_key =
            KeyPair::from_der_and_sign_algo(&self.private_key_der()?, &PKCS_ED25519).unwrap();
        Ok(private_key)
    }
    /// Return the needed private_key format for QUIC
    pub fn private_key_der(&self) -> Result<PrivateKeyDer<'static>, VirshleError> {
        // let private_key = KeyPair::from_pem(&self.private_key).unwrap();
        let der = self.private_key.clone();
        let der: PrivateKeyDer<'static> =
            PrivateKeyDer::from_pem(SectionKind::PrivateKey, der).unwrap();
        Ok(der)
    }
    /// Return the needed certificate format for QUIC
    pub fn certificate_der(&self) -> Result<Vec<CertificateDer<'static>>, VirshleError> {
        let certs = vec![
            CertificateDer::from_pem(SectionKind::Certificate, self.certificate.clone()).unwrap(),
        ];
        Ok(certs)
    }
    /// Generate a new certificate.
    pub fn generate_new_certificate(&self) -> Result<String, VirshleError> {
        let certificate = CertificateParams::new(vec![])
            .unwrap()
            .self_signed(&self.private_key()?)
            .unwrap();
        let pem = certificate.pem();
        Ok(pem)
    }

    /// Return a human readable peer ID based on peer public key.
    pub fn did(&self) -> Result<String, VirshleError> {
        let mut radicle = self.private_key.clone();
        radicle.truncate(32);
        let bytes: [u8; 32] = radicle.try_into().unwrap();
        let rad_key = radicle_crypto::PublicKey::from(PublicKeyBytes::from(bytes));
        let did = rad_key.to_human();
        Ok(did)
    }
}
impl Node {
    /// Get private key from system path or raw string.
    /// Generated an ed25519 key with:
    /// ```sh
    /// openssl genpkey -algorithm ed25519 -out privkey.pem
    /// ````
    pub fn get_private_key(key_or_path: &str) -> Result<Vec<u8>, VirshleError> {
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

            trace!("Reading private_key at path: {:#?}.", origin);
            key_or_path = fs::read_to_string(origin)?;
        }
        match KeyPair::from_pem(&key_or_path) {
            Ok(key) => Ok(key.serialize_der()),
            Err(e) => {
                let err = LibError::builder()
                    .msg("Couldn't parse private_key")
                    .help(&format!("{:?}", e))
                    .build();
                return Err(err.into());
            }
        }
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
            key_or_path = fs::read_to_string(origin)?;
        }

        match CertificateDer::from_pem(SectionKind::Certificate, key_or_path.clone().into_bytes()) {
            Some(_) => Ok(key_or_path.into_bytes()),
            None => {
                let err = LibError::builder()
                    .msg("Couldn't parse certificate")
                    .help("")
                    .build();
                return Err(err.into());
            }
        }
    }
}

/// Nodes maximum staturation values in percentage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Limits {
    disk_max_reservation: f64,
    ram_max_reservation: f64,
    cpu_max_reservation: f64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            disk_max_reservation: 95_f64,
            ram_max_reservation: 250_f64,
            cpu_max_reservation: 300_f64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn generate_node_w_random_keys() -> Result<()> {
        let node = Node::default();
        println!("{:?}", node);
        Ok(())
    }
    #[test]
    fn generate_node_from_key_paths() -> Result<()> {
        let node = Node {
            private_key: Node::get_private_key("./keys/privkey.pem")?,
            certificate: Node::get_certificate("./keys/certificate.pem")?,
            ..Default::default()
        };
        println!("{:?}", node);
        Ok(())
    }
    #[test]
    fn node_to_did() -> Result<()> {
        let node = Node::default();
        let did = node.did()?;
        println!("{}", did);
        Ok(())
    }
    #[test]
    fn generate_new_cert() -> Result<()> {
        let node = Node::default();
        let cert = node.generate_new_certificate()?;
        // let cert = node.certificate()?.pem();
        println!("{}", cert);
        Ok(())
    }
}
