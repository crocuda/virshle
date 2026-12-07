use std::fmt;
use url::Url;

use serde::{Deserialize, Serialize};
use users::{get_current_uid, get_user_by_uid};

// Error Handling
use miette::Result;
use virshle_error::{LibError, VirshleError};

/// Remote uris is greatly inspired by libvirt uri specs.
/// driver[+transport]://[username@][hostname][:port]/[path][?extraparameters]
/// https://libvirt.org/uri.html
///
/// It only provides **local** and **ssh** connectors.
///
/// example:
///- "file:///path/to/socket"
///- "ssh://admin@server/path/to/socket"
///- "tcp://admin@server:8080"
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub enum Uri {
    LocalUri(LocalUri),
    // A connection to
    TcpUri(TcpUri),
}
impl fmt::Display for Uri {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let string = match self {
            Uri::LocalUri(uri) => uri.to_string(),
            Uri::TcpUri(uri) => uri.to_string(),
        };
        write!(f, "{}", string)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct SshUri {
    pub user: String,
    pub host: String,
    pub path: String,
    pub port: u64,
}
impl Default for SshUri {
    fn default() -> Self {
        let user = get_user_by_uid(get_current_uid()).unwrap();
        let username = user.name().to_str().unwrap().to_owned();
        Self {
            user: username,
            host: "localhost".to_owned(),
            // path: NodeServer::get_socket().unwrap(),
            path: "".to_owned(),
            port: 22,
        }
    }
}
impl fmt::Display for SshUri {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "ssh://{}@{}:{}", self.user, self.host, self.path)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct LocalUri {
    pub path: String,
}
impl fmt::Display for LocalUri {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "unix://{}", self.path)
    }
}
impl Default for LocalUri {
    fn default() -> Self {
        Self {
            // path: NodeServer::get_socket().unwrap(),
            path: "".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct TcpUri {
    pub host: String,
    pub port: u64,
}
impl fmt::Display for TcpUri {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "tcp://{}:{}", self.host, self.port)
    }
}
impl Default for TcpUri {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: 80,
        }
    }
}

impl Uri {
    pub fn new(string: &str) -> Result<Self, VirshleError> {
        let url = Url::parse(string)?;
        match url.scheme() {
            "unix" => Ok(Self::LocalUri(LocalUri::new(string)?)),
            "tcp" => Ok(Self::TcpUri(TcpUri::new(string)?)),
            _ => Err(LibError::builder()
                .msg("Couldn't determine the uri scheme")
                .help("Try ssh://, tcp:// or unix://")
                .build()
                .into()),
        }
    }
    pub fn get_host(&self) -> Result<String, VirshleError> {
        let host = match self {
            Uri::TcpUri(e) => e.host.to_owned(),
            Uri::LocalUri(_) => "localhost".to_owned(),
        };
        Ok(host)
    }
}
impl LocalUri {
    /// Helper to easily parse a url with lacking segments into a virshle socket uri.
    pub fn new(url: &str) -> Result<LocalUri, VirshleError> {
        let url = Url::parse(url)?;
        let mut uri = LocalUri::default();
        // An empty path is parsed as "/" by the Url lib.
        if url.path() != "/" {
            uri.path = url.path().to_owned();
        }
        Ok(uri)
    }
}
impl TcpUri {
    /// Helper to easily parse a url with lacking segments into a virshle ssh uri.
    pub fn new(url: &str) -> Result<TcpUri, VirshleError> {
        let url = Url::parse(url)?;

        let mut uri = TcpUri::default();
        // Set host if some or fallback to default localhost.
        if let Some(host) = url.host_str() {
            uri.host = host.to_owned();
        }
        // Set port if some.
        if let Some(port) = url.port() {
            uri.port = port.into();
        }
        Ok(uri)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn try_parse_default_uri() -> Result<()> {
        let uri = "unix:///path/to/socket";
        let url = Uri::LocalUri(LocalUri {
            path: "/path/to/socket".to_owned(),
        });
        let res = Uri::new(uri)?;
        assert_eq!(url, res);
        Ok(())
    }
    #[tokio::test]
    async fn try_parse_tcp_uri() -> Result<()> {
        let uri = "tcp://server:80";
        let url = Uri::TcpUri(TcpUri {
            host: "server".to_owned(),
            port: 80,
        });
        let res = Uri::new(uri)?;
        assert_eq!(url, res);
        Ok(())
    }
}
