use super::peer;
use super::{Node, Peer};

// RPC
use quinn::{
    ClientConfig,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
    rustls::{
        self, DigitallySignedStruct, SignatureScheme, client,
        crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature},
        pki_types::{CertificateDer, ServerName, UnixTime},
        server,
    },
};
use remoc::codec;
use remoc::prelude::*;
use std::net::SocketAddr;

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::RwLock;

// Error
use anyhow::Error;
use miette::Result;
use tracing::{self, Instrument, info_span, instrument};
use virshle_error::{VirshleError, WrapError};

pub const SERVER_URL: &str = "[::1]:7120";
const CLIENT_URL: &str = "[::1]:7121";

/// Server
impl Node {
    /// Serve remoc on a QUIC endpoint
    pub async fn serve(&self) -> Result<(), VirshleError> {
        let config = quinn::ServerConfig::with_single_cert(
            self.certificates_der()?,
            self.private_key_der()?,
        )
        .unwrap();
        let endpoint = quinn::Endpoint::server(config, SERVER_URL.parse().unwrap())?;

        let peer: Arc<RwLock<Peer>> = Arc::new(RwLock::new(self.try_into()?));
        while let Some(incoming) = endpoint.accept().await {
            let peer = peer.clone();
            tokio::spawn(
                async move {
                    tracing::info!("RPC server listening on port {}", &SERVER_URL);
                    let Ok(connection) = incoming.await else {
                        return;
                    };
                    let Ok((quic_tx, quic_rx)) = connection.accept_bi().await else {
                        return;
                    };
                    let (server, client) =
                        peer::PeerMethodsServerSharedMut::<_, codec::Default>::new(peer);
                    remoc::Connect::io(remoc::Cfg::default(), quic_rx, quic_tx)
                        .provide(client)
                        .await
                        .unwrap();

                    // Serve incoming requests from the client on this task.
                    // Calls taking `&self` are executed in parallel, while calls taking
                    // `&mut self` are serialized through the lock on the counter object.
                    server.serve().await.unwrap();
                }
                .instrument(info_span!("incoming")),
            );
        }

        Ok(())
    }
}

/// Client
impl Node {
    /// QUIC Client to connect to the remote QUIC endpoint.
    /// Only accepts certificates present in configuration.
    fn configure_client(&self) -> Result<ClientConfig, VirshleError> {
        let peers: Vec<Peer> = vec![];
        let crypto = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(ServerVerifier::new(&self, &peers))
        .with_no_client_auth();

        let client_config =
            ClientConfig::new(Arc::new(QuicClientConfig::try_from(crypto).unwrap()));

        Ok(client_config)
    }

    /// Connects to a Remoc endpoint over QUIC.
    /// INFO: Usually `server_name` must match the certificate of the server.
    pub async fn connect(&self) -> Result<peer::PeerMethodsClient, VirshleError> {
        let mut endpoint = quinn::Endpoint::client(CLIENT_URL.parse().unwrap())?;
        endpoint.set_default_client_config(self.configure_client()?);

        let connection = endpoint
            .connect(SERVER_URL.parse().unwrap(), "virshle")
            .unwrap()
            .await
            .unwrap();
        if let Some(identity) = connection.peer_identity() {
            let certs = identity
                .downcast_ref::<Vec<rustls::pki_types::CertificateDer>>()
                .expect("rustls peer identity");

            // if !is_authorized(certs).await {
            //     connection.close(0u32.into(), b"unauthorized");
            // }
        }

        let (quic_tx, quic_rx) = connection.open_bi().await.unwrap();
        let (server, client) =
            peer::PeerMethodsServerRef::<Peer, codec::Default>::new(&self.try_into()?);
        let client: peer::PeerMethodsClient =
            remoc::Connect::io(remoc::Cfg::default(), quic_rx, quic_tx)
                .consume()
                .await
                .unwrap();

        Ok(client)
    }
}

/// Implementation of `ServerCertVerifier` that only verifies
/// peer certificates present in configuration as trustworthy.
#[derive(Debug)]
struct ServerVerifier {
    crypto: Arc<CryptoProvider>,
    node: Arc<Node>,
    peers: Arc<Vec<Peer>>,
}
impl ServerVerifier {
    fn new(node: &Node, peers: &Vec<Peer>) -> Arc<Self> {
        Arc::new(Self {
            crypto: Arc::new(rustls::crypto::aws_lc_rs::default_provider()),
            node: Arc::new(node.to_owned()),
            peers: Arc::new(peers.to_owned()),
        })
    }
}
impl client::danger::ServerCertVerifier for ServerVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<client::danger::ServerCertVerified, rustls::Error> {
        // Node is connecting to self.
        if _end_entity == &self.node.certificate_der().unwrap() {
            return Ok(client::danger::ServerCertVerified::assertion());
        }
        Ok(client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<client::danger::HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.crypto.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<client::danger::HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.crypto.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.crypto
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Implementation of `ClientCertVerifier` that only verifies
/// peer certificates present in configuration as trustworthy.
#[derive(Debug)]
struct ClientVerifier {
    crypto: Arc<CryptoProvider>,
    node: Arc<Node>,
    peers: Arc<Vec<Peer>>,
}
impl server::danger::ClientCertVerifier for ClientVerifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        return &[];
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<server::danger::ClientCertVerified, rustls::Error> {
        // Node is connecting to self.
        if _end_entity == &self.node.certificate_der().unwrap() {
            return Ok(server::danger::ClientCertVerified::assertion());
        }
        Ok(server::danger::ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<client::danger::HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.crypto.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<client::danger::HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.crypto.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.crypto
            .signature_verification_algorithms
            .supported_schemes()
    }
}
