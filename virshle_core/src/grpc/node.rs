pub mod info;
use info::NodeInfo;

use super::ConnectionState;

// Keys
use quinn::rustls::pki_types::{
    CertificateDer, PrivateKeyDer,
    pem::{
        PemObject,
        SectionKind::{self},
    },
};
use rcgen::{Certificate, CertificateParams, KeyPair, PKCS_ED25519, PublicKeyData};

// RPC
use remoc::rtc;

use serde::{Deserialize, Serialize};

// Error
use miette::Result;
use tracing::instrument;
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
        Node {
            alias: "default".to_owned(),
            private_key: private_key.serialize_der(),
            certificate: certificate.der().iter().map(|e| *e).collect(),
            limits: None,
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
    pub fn certificates_der(&self) -> Result<Vec<CertificateDer<'static>>, VirshleError> {
        let certs = vec![
            CertificateDer::from_pem(SectionKind::Certificate, self.certificate.clone()).unwrap(),
        ];
        Ok(certs)
    }
    /// Return the needed certificate format for QUIC
    pub fn certificate_der(&self) -> Result<CertificateDer<'static>, VirshleError> {
        let cert =
            CertificateDer::from_pem(SectionKind::Certificate, self.certificate.clone()).unwrap();
        Ok(cert)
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

    /// Convert node public key into human readable string.
    pub fn did(&self) -> Result<String, VirshleError> {
        let key = self.private_key()?.public_key_raw().to_owned();
        crate::grpc::did(&key)
    }
}

#[remoc::rtc::remote(tracing)]
pub trait NodeMethods {
    #[tracing(level = "trace")]
    async fn get_info(&self) -> Result<NodeInfo, VirshleError>;
}

impl NodeMethods for Node {
    #[instrument(ret, skip_all, level = "debug")]
    async fn get_info(&self) -> Result<NodeInfo, VirshleError> {
        let info = NodeInfo::get().await?;
        // let state = rest.connection.get_state().await?;
        // match state {
        //     ConnectionState::DaemonUp => {
        //         if rest.open().await.is_ok() && rest.ping().await.is_ok() {
        //             info = rest.get("/node/info").await?.to_value().await.ok();
        //         }
        //     }
        //     _ => {
        //         let help = format!("ConnectionState: {}", state.display());
        //         let message = format!("Node {:#?} is unreachable.", peer.alias);
        //         let err: VirshleError = LibError::builder()
        //             .msg("Node {:#?} is unreachable.")
        //             .help(&help)
        //             .build()
        //             .into();
        //         warn!("{:#?}", err);
        //     }
        // };
        // Ok((state, info))
        Ok(info)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Limits {
    disk_max_reservation: u64,
    ram_max_reservation: u64,
    cpu_max_reservation: u64,
}

pub mod parse {
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::path::PathBuf;

    // Keys
    use quinn::rustls::pki_types::{
        CertificateDer, PrivateKeyDer,
        pem::{
            PemObject,
            SectionKind::{self},
        },
    };
    use rcgen::KeyPair;

    use crate::utils::reverse_human_bytes;

    use tracing::trace;
    use virshle_error::{LibError, VirshleError};

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Node {
        pub alias: String,
        /// Key in DER/PEM format.
        pub private_key: String,
        /// Certificate derived from private key in DER/PEM format.
        pub certificate: String,
        pub limits: Option<Limits>,
    }
    impl TryInto<super::Node> for Node {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Node, Self::Error> {
            (&self).try_into()
        }
    }
    impl TryInto<super::Node> for &Node {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Node, Self::Error> {
            let limits = if let Some(ref limits) = self.limits {
                Some(limits.try_into()?)
            } else {
                None
            };
            Ok(super::Node {
                alias: self.alias.clone(),
                private_key: Node::get_private_key("./keys/privkey.pem")?,
                certificate: Node::get_certificate("./keys/certificate.pem")?,
                limits: limits,
            })
        }
    }
    impl Node {
        /// Get certificate from system path or raw string.
        /// Generated a certificate from private_key with:
        /// ```sh
        /// openssl req -x509 -key ./privkey.pem -noenc
        /// ````
        pub fn get_certificate(key_or_path: &str) -> Result<Vec<u8>, VirshleError> {
            crate::grpc::get_certificate(key_or_path)
        }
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
    }

    /// A node maximum staturation values.
    ///
    /// Example:
    ///
    /// ``` toml
    /// disk = "100TiB"
    /// ram = "10GiB"
    /// ncpu = "192" # 64 * 3
    /// ```
    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Limits {
        disk: String,
        ram: String,
        ncpu: String,
    }
    impl TryInto<super::Limits> for Limits {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Limits, Self::Error> {
            (&self).try_into()
        }
    }
    impl TryInto<super::Limits> for &Limits {
        type Error = VirshleError;
        fn try_into(self) -> Result<super::Limits, Self::Error> {
            Ok(super::Limits {
                disk_max_reservation: reverse_human_bytes(&self.disk)?,
                ram_max_reservation: reverse_human_bytes(&self.ram)?,
                cpu_max_reservation: reverse_human_bytes(&self.ncpu)?,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miette::{IntoDiagnostic, Result};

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
            private_key: parse::Node::get_private_key("./keys/privkey.pem")?,
            certificate: parse::Node::get_certificate("./keys/certificate.pem")?,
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
        let node = Node {
            private_key: parse::Node::get_private_key("./keys/privkey.pem")?,
            certificate: parse::Node::get_certificate("./keys/certificate.pem")?,
            ..Default::default()
        };
        let cert = node.generate_new_certificate()?;
        println!("{}", cert);
        Ok(())
    }
    #[tokio::test]
    async fn node_key_and_certs_parsing() -> Result<()> {
        let node = Node::default();
        // Test key/cert validity
        let config = quinn::ServerConfig::with_single_cert(
            node.certificates_der()?,
            node.private_key_der()?,
        )
        .unwrap();
        let node = Node {
            private_key: parse::Node::get_private_key("./keys/privkey.pem")?,
            certificate: parse::Node::get_certificate("./keys/certificate.pem")?,
            ..Default::default()
        };
        // Test key/cert validity
        let config = quinn::ServerConfig::with_single_cert(
            node.certificates_der()?,
            node.private_key_der()?,
        )
        .unwrap();
        let node = Node {
            private_key: parse::Node::get_private_key(
                r#"
            -----BEGIN PRIVATE KEY-----
            MC4CAQAwBQYDK2VwBCIEINPjL9M28Cj8ikBFRPO8dOmU+fin4Y/iVzAO6t9a6FTC
            -----END PRIVATE KEY-----
            "#,
            )?,
            certificate: parse::Node::get_certificate(
                r#"
            -----BEGIN CERTIFICATE-----
            MIIBAzCBtqADAgECAhRryLG/1DHv4Mu9QBX3qrueijcSojAFBgMrZXAwITEfMB0G
            A1UEAwwWcmNnZW4gc2VsZiBzaWduZWQgY2VydDAgFw03NTAxMDEwMDAwMDBaGA80
            MDk2MDEwMTAwMDAwMFowITEfMB0GA1UEAwwWcmNnZW4gc2VsZiBzaWduZWQgY2Vy
            dDAqMAUGAytlcAMhAEfhbk5xKdw98ORP6nAVczBZQKgKSdS+2fCcEVbtBtAIMAUG
            AytlcANBAHsveJ5q1mqp/pvXkBu/a4LXirbrzHZElDR54M8E/AY1wruX5W8YKYQN
            mWQ/tORZ4+I4UH1Rqnb3C5vJlE5TcAM=
            -----END CERTIFICATE-----
                "#,
            )?,
            ..Default::default()
        };
        // Test key/cert validity
        let config = quinn::ServerConfig::with_single_cert(
            node.certificates_der()?,
            node.private_key_der()?,
        )
        .unwrap();

        Ok(())
    }
}
