// Error
use miette::{IntoDiagnostic, Result};
use tracing::trace;
use virshle_error::{LibError, VirshleError, WrapError};

pub mod methods;
pub mod node;
pub mod peer;
pub mod server;
pub mod utils;

pub use node::Node;

#[tokio::main]
pub async fn main() -> Result<(), VirshleError> {
    let node = Node::default();
    println!("{:#?}", node);
    node.serve().await.unwrap();
    Ok(())
}
