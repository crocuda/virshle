pub mod response;

use crate::connection::Stream;
use crate::connection::{Connection, ConnectionHandle};
pub use response::Response;

// Http
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::{Request, Response as HyperResponse, StatusCode};
use hyper_util::rt::TokioIo;

use serde::Serialize;
use std::time;
use tokio::time::timeout;

// Socket
use tokio::spawn;
use tokio::task::JoinHandle;

// Serde
use derivative::Derivative;

use std::future::Future;
// Error Handling
use miette::{Error, Result};
use tracing::{error, trace};
use virshle_error::{LibError, VirshleError, WrapError};

#[derive(Derivative)]
#[derivative(Debug)]
pub struct RestClient {
    #[derivative(Debug = "ignore")]
    pub connection: Connection,
    #[derivative(Debug = "ignore")]
    handle: Option<StreamHandle>,
    pub base_url: Option<String>,
    ping_url: Option<String>,
}
impl RestClient {
    pub fn ping_url(&mut self, ping_url: &str) {
        self.ping_url = Some(ping_url.to_owned());
    }
    pub fn base_url(&mut self, base_url: &str) {
        self.base_url = Some(base_url.to_owned());
    }
    pub fn get_ping_url(&mut self) -> String {
        if let Some(ping_url) = self.ping_url.clone() {
            ping_url
        } else {
            "/".to_owned()
        }
    }
    pub fn make_endpoint(&mut self, endpoint: &str) -> String {
        // Prefix endpoint with a base.
        if let Some(base_url) = &self.base_url {
            format!("{}{}", base_url, endpoint)
        } else {
            endpoint.to_owned()
        }
    }
}

pub struct StreamHandle {
    sender: http1::SendRequest<Full<Bytes>>,
    connection: JoinHandle<Result<(), hyper::Error>>,
}

pub trait Rest {
    ///
    /// Open connection to:
    /// - a unix socket,
    /// - a unix socket through ssh on a remote
    ///
    /// Do the http1 or http2 handshake.
    ///
    /// And return a gRpc or REST or cli.
    ///
    fn open(&mut self) -> impl Future<Output = Result<&mut Self, VirshleError>> + Send;

    /// Send the http request.
    /// Internally used by get(), post() and put() methods.
    fn send(
        &mut self,
        endpoint: &str,
        request: &Request<Full<Bytes>>,
    ) -> impl Future<Output = Result<Response, VirshleError>> + Send;

    fn ping(&mut self) -> impl Future<Output = Result<(), VirshleError>> + Send;

    /// Send an http GET request to socket.
    /// # Arguments:
    /// - path: the url enpoint (ex:"/vm/info")
    fn get(&mut self, enpoint: &str)
    -> impl Future<Output = Result<Response, VirshleError>> + Send;

    /// Send an http POST request to socket.
    /// # Arguments:
    /// - path: the url enpoint (ex:"/vm/info")
    fn post<T>(
        &mut self,
        enpoint: &str,
        body: Option<T>,
    ) -> impl Future<Output = Result<Response, VirshleError>> + Send
    where
        T: Serialize + Send;
    /*
     * Send an http PUT request to socket.
     * Arguments:
     * - path: the url enpoint (ex:"/vm/info")
     */
    fn put<T>(
        &mut self,
        enpoint: &str,
        body: Option<T>,
    ) -> impl Future<Output = Result<Response, VirshleError>> + Send
    where
        T: Serialize + Send;
}

impl Rest for RestClient {
    async fn open(&mut self) -> Result<&mut Self, VirshleError> {
        if self.handle.is_none() {
            match self.connection.open().await {
                Ok(stream) => {
                    // Test handshake
                    let handle = handshake(stream).await?;
                    self.handle = Some(handle);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(self)
    }

    #[tracing::instrument(skip_all)]
    async fn send(
        &mut self,
        endpoint: &str,
        request: &Request<Full<Bytes>>,
    ) -> Result<Response, VirshleError> {
        trace!("{:#?}", request);

        // Ensure connection is open and has a stream handle.
        self.open().await?;

        if let Some(handle) = &mut self.handle {
            let response: Result<HyperResponse<Incoming>, _> =
                handle.sender.send_request(request.to_owned()).await;
            match response {
                Ok(response) => {
                    let status: StatusCode = response.status();
                    let response: Response = Response::new(&endpoint, response);
                    trace!("{:#?}", response);

                    if !status.is_success() {
                        let status = status.to_string();
                        error!("{}", status);
                    }

                    Ok(response)
                }
                Err(e) => {
                    error!("{:#?}", e);
                    Err(e.into())
                }
            }
        } else {
            let err = LibError::builder()
                .msg("Connection has no handler.")
                .help("open connection first.")
                .build();
            return Err(err.into());
        }
    }

    /// Test http enpoint responsiveness after connection is open.
    async fn ping(&mut self) -> Result<(), VirshleError> {
        // Ensure connection is open and has a stream handle.
        self.open().await?;

        // A running cloud-hypervisor process can be clunky
        // and wait forever after a handshake so we test http response
        // duration.
        // Test ping endpoint response.
        let request = Request::builder()
            .uri(self.get_ping_url())
            .method("GET")
            // .header("Host", "localhost")
            .header("server", "Virshle API")
            .body(Full::new(Bytes::new()))?;

        if let Some(handle) = &mut self.handle {
            // Timeout reponse and return succesfully if a response is sent,
            // Wether it is a succesful response or an error message.
            let time: u64 = 1000;

            let response = handle.sender.send_request(request.to_owned());
            let _response = timeout(time::Duration::from_millis(time), response).await;
            match _response {
                Ok(_) => Ok(()),
                Err(e) => {
                    let err = LibError::builder()
                        .msg(&e.to_string())
                        .help(&format!("Request timeout reached ({time}ms)."))
                        .build();
                    Err(err.into())
                }
            }
        } else {
            let err = LibError::builder()
                .msg("Connection has no handler.")
                .help("open connection first.")
                .build();
            return Err(err.into());
        }
    }

    async fn get(&mut self, endpoint: &str) -> Result<Response, VirshleError> {
        let endpoint = self.make_endpoint(endpoint);
        let request = Request::builder()
            .uri(&endpoint)
            .method("GET")
            // .header("Host", "localhost")
            .header("server", "Virshle API")
            .body(Full::new(Bytes::new()));

        self.send(&endpoint, &request?).await
    }

    async fn post<T>(&mut self, endpoint: &str, body: Option<T>) -> Result<Response, VirshleError>
    where
        T: Serialize,
    {
        let endpoint = self.make_endpoint(endpoint);
        let request = Request::builder()
            .uri(&endpoint)
            .method("POST")
            // .header("Host", "localhost")
            .header("server", "Virshle API")
            .header("Content-Type", "application/json");

        let request = match body {
            None => request.body(Full::new(Bytes::new())),
            Some(value) => request.body(Full::new(Bytes::from(
                serde_json::to_value(value).unwrap().to_string(),
            ))),
        };
        self.send(&endpoint, &request?).await
    }

    async fn put<T>(&mut self, endpoint: &str, body: Option<T>) -> Result<Response, VirshleError>
    where
        T: Serialize,
    {
        let endpoint = self.make_endpoint(endpoint);
        let request = Request::builder()
            .uri(&endpoint)
            .method("PUT")
            // .header("Host", "localhost")
            .header("server", "Virshle API")
            .header("Content-Type", "application/json");

        let request = match body {
            None => request.body(Full::new(Bytes::new())),
            Some(value) => request.body(Full::new(Bytes::from(
                serde_json::to_value(value).unwrap().to_string(),
            ))),
        };
        self.send(&endpoint, &request?).await
    }
}

pub async fn handshake(stream: Stream) -> Result<StreamHandle, VirshleError> {
    match stream {
        Stream::Socket(v) => {
            let v = TokioIo::new(v);
            match http1::handshake(v).await {
                Ok((sender, connection)) => {
                    let handle = StreamHandle {
                        sender,
                        connection: spawn(async move { connection.await }),
                    };
                    trace!("http1 handshake succeeded");
                    Ok(handle)
                }
                Err(e) => {
                    let message = "Counldn't reach rest api (http1 handshake error)";
                    let help = "Is a rest api running on the socket?";
                    let err = WrapError::builder()
                        .msg(&message)
                        .help(&help)
                        .origin(Error::from_err(e))
                        .build();
                    return Err(err.into());
                }
            }
        }
        Stream::Tcp(v) => {
            let v = TokioIo::new(v);
            match http1::handshake(v).await {
                Ok((sender, connection)) => {
                    let handle = StreamHandle {
                        sender,
                        connection: spawn(async move { connection.await }),
                    };
                    trace!("http1 handshake succeeded");
                    Ok(handle)
                }
                Err(e) => {
                    let message = "Counldn't reach rest api (http1 handshake error)";
                    let help = "Is a rest api running on the socket?";
                    let err = WrapError::builder()
                        .msg(&message)
                        .help(&help)
                        .origin(Error::from_err(e))
                        .build();
                    return Err(err.into());
                }
            }
        }
    }
}
impl Into<RestClient> for Connection {
    fn into(self) -> RestClient {
        let cli = RestClient {
            connection: self,
            handle: None,
            base_url: None,
            ping_url: None,
        };
        cli
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_make_rest_cli() -> Result<()> {
        Ok(())
    }
}
