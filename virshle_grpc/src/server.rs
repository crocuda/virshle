use crate::Node;

// RPC
use quinn::{
    ClientConfig,
    rustls::pki_types::{CertificateDer, PrivateKeyDer},
};
use remoc::prelude::*;
use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

// Error
use anyhow::Error;
use miette::Result;
use tracing::info;
use virshle_error::{VirshleError, WrapError};

const SERVER_URL: &str = "[::1]:7120";
const CLIENT_URL: &str = "[::1]:7121";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MyInitialRsp {}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MyInitialReq {}

impl Node {
    pub async fn serve(&self) -> Result<(), VirshleError> {
        let config =
            quinn::ServerConfig::with_single_cert(self.certificate_der()?, self.private_key_der()?)
                .unwrap();
        let endpoint = quinn::Endpoint::server(config, SERVER_URL.parse().unwrap())?;

        while let Some(incoming) = endpoint.accept().await {
            tokio::spawn(async move {
                let Ok(connection) = incoming.await else {
                    return;
                };
                let Ok((quic_tx, quic_rx)) = connection.accept_bi().await else {
                    return;
                };

                let Ok((conn, tx, rx)) =
                    remoc::Connect::io(remoc::Cfg::default(), quic_rx, quic_tx).await
                else {
                    return;
                };
                tokio::spawn(conn);

                Self::serve_client(tx, rx).await;
            });
        }

        info!("RPC server listening on port {}", &SERVER_URL);
        Ok(())
    }

    async fn serve_client(
        mut tx: rch::base::Sender<MyInitialRsp>,
        mut rx: rch::base::Receiver<MyInitialReq>,
    ) {
        while let Ok(Some(_req)) = rx.recv().await {
            // Handle the initial request here; from this point on your application
            // exchanges further channels and remote objects over the connection.
            if tx.send(MyInitialRsp {}).await.is_err() {
                break;
            }
        }
    }
    /// Connects to a Remoc endpoint over QUIC.
    ///
    /// `server_name` must match the certificate of the server.
    pub async fn connect(
        &self,
    ) -> Result<
        (
            rch::base::Sender<MyInitialReq>,
            rch::base::Receiver<MyInitialRsp>,
        ),
        VirshleError,
    > {
        let mut endpoint = quinn::Endpoint::client(CLIENT_URL.parse().unwrap())?;
        endpoint.set_default_client_config(ClientConfig::try_with_platform_verifier().unwrap());

        let connection = endpoint
            .connect(SERVER_URL.parse().unwrap(), "virshle")
            .unwrap()
            .await
            .unwrap();
        let (quic_tx, quic_rx) = connection.open_bi().await.unwrap();

        let (conn, tx, rx) = remoc::Connect::io(remoc::Cfg::default(), quic_rx, quic_tx)
            .await
            .unwrap();
        tokio::spawn(conn);

        Ok((tx, rx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miette::{IntoDiagnostic, Result};

    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn server_ping() -> Result<()> {
        let node = Node::default();
        // Run RPC server in separate thread.
        let node_clone = node.clone();
        let server_handle =
            tokio::spawn(async move { node_clone.serve().await.into_diagnostic().unwrap() });

        node.connect().await?;

        // Test methods

        // Stop server.
        server_handle.abort();

        Ok(())
    }
}
