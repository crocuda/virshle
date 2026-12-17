use bon::bon;
use miette::{Diagnostic, Report};
pub use pipelight_error::{CastError, JsonError, PipelightError, TomlError};

use serde::{Deserialize, Serialize};

use thiserror::Error;
use tracing::error;

#[derive(Debug, Error, Diagnostic, Deserialize)]
pub enum VirshleError {
    ////////////////////////////////
    // Lib native errors
    #[error(transparent)]
    #[diagnostic(transparent)]
    #[serde(skip)]
    WrapError(#[from] WrapError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    LibError(#[from] LibError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    ConnectionError(#[from] ConnectionError),

    #[error(transparent)]
    #[diagnostic(transparent)]
    VirshleErrorResponse(#[from] VirshleErrorResponse),

    ////////////////////////////////
    // Type convertion
    #[error(transparent)]
    #[diagnostic(code(io::error))]
    #[serde(skip)]
    IoError(#[from] std::io::Error),

    #[error(transparent)]
    #[diagnostic(code(parse::error))]
    #[serde(skip)]
    ParseIntError(#[from] std::num::ParseIntError),

    #[error(transparent)]
    #[diagnostic(code(parse::error))]
    #[serde(skip)]
    ParseError(#[from] url::ParseError),

    #[error(transparent)]
    #[diagnostic(code(serde::error))]
    #[serde(skip)]
    SerdeError(#[from] serde_json::Error),

    #[error(transparent)]
    #[diagnostic(code(virshle::bat::error))]
    #[serde(skip)]
    StrumError(#[from] strum::ParseError),

    #[error(transparent)]
    #[diagnostic(code(virshle::bat::error))]
    #[serde(skip)]
    BatError(#[from] bat::error::Error),

    #[error(transparent)]
    #[diagnostic(transparent)]
    #[serde(skip)]
    CastError(#[from] CastError),

    #[error(transparent)]
    #[diagnostic(code(utf8::error))]
    #[serde(skip)]
    Utf8Error(#[from] std::string::FromUtf8Error),

    #[error(transparent)]
    #[diagnostic(code(uuid::error))]
    #[serde(skip)]
    UuidError(#[from] uuid::Error),

    #[error(transparent)]
    #[diagnostic(code(io::error))]
    #[serde(skip)]
    ReqwestError(#[from] reqwest::Error),

    ////////////////////////////////
    // Process execution
    #[error(transparent)]
    #[diagnostic(transparent)]
    #[serde(skip)]
    PipelightError(#[from] PipelightError),

    // Database
    #[error(transparent)]
    #[diagnostic(code(sea_orm::error))]
    #[serde(skip)]
    SeaOrmError(#[from] sea_orm::DbErr),

    // Http
    #[error(transparent)]
    #[diagnostic(code(hyper::error))]
    #[serde(skip)]
    HyprError(#[from] hyper::Error),

    #[error(transparent)]
    #[diagnostic(code(hyper::error))]
    #[serde(skip)]
    HyprHttpError(#[from] hyper::http::Error),

    // Env var error
    // Mainly use to get ssh_auth_agent socket.
    #[error(transparent)]
    #[diagnostic(code(env::error))]
    #[serde(skip)]
    EnvError(#[from] std::env::VarError),

    // Env var error
    // Mainly use to get ssh_auth_agent socket.
    #[error(transparent)]
    #[diagnostic(code(future::error))]
    #[serde(skip)]
    JoinError(#[from] tokio::task::JoinError),

    #[error(transparent)]
    #[diagnostic(code(future::error))]
    #[serde(skip)]
    GlobalTracerError(#[from] tracing::subscriber::SetGlobalDefaultError),
}

/// A config error with help higher origin
/// Can be recursively chained.
#[derive(Debug, Error, Diagnostic)]
#[error("{}", message)]
#[diagnostic(code(virshle::wrap::error))]
pub struct WrapError {
    pub message: String,
    #[diagnostic_source]
    pub origin: Report,
    #[help]
    pub help: String,
}

#[bon]
impl WrapError {
    #[builder]
    pub fn new(msg: &str, help: &str, origin: Report) -> Self {
        Self {
            message: msg.to_owned(),
            help: help.to_owned(),
            origin,
        }
    }
}
/// A root cause error with no inner origin
#[derive(Debug, Error, Diagnostic, Deserialize)]
#[error("{}", message)]
#[diagnostic(code(virshle::lib::error))]
pub struct LibError {
    pub message: String,
    #[help]
    pub help: String,
}
#[bon]
impl LibError {
    #[builder]
    pub fn new(msg: &str, help: &str) -> Self {
        Self {
            message: msg.to_owned(),
            help: help.to_owned(),
        }
    }
}

#[derive(Debug, Error, Diagnostic, Deserialize)]
pub enum ConnectionError {
    #[error("socket not found")]
    SocketNotFound,
    #[error("daemon is down")]
    DaemonDown,
}

#[derive(Debug, Clone, Serialize, Deserialize, Error, Diagnostic)]
#[error("{}", message)]
#[diagnostic(code(api::error))]
pub struct VirshleErrorResponse {
    pub message: String,
    pub help: String,
}
