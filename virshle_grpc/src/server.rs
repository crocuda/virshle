use crate::VmServiceServer;

// Grpc
use http::header::HeaderName;
use std::time::Duration;
use tonic::{Request, Response, Status};
use tonic_web::GrpcWebLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
// Proto
use crate::VmService;

// Error
use tracing::info;
use virshle_error::{VirshleError, WrapError};

const BASE_URL: &str = "[::1]:7120";

const DEFAULT_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const DEFAULT_EXPOSED_HEADERS: [HeaderName; 3] = [
    HeaderName::from_static("grpc-status"),
    HeaderName::from_static("grpc-message"),
    HeaderName::from_static("grpc-status-details-bin"),
];
const DEFAULT_ALLOW_HEADERS: [HeaderName; 4] = [
    HeaderName::from_static("x-grpc-web"),
    HeaderName::from_static("content-type"),
    HeaderName::from_static("x-user-agent"),
    HeaderName::from_static("grpc-timeout"),
];

#[derive(Default)]
pub struct Server;

pub async fn run() -> Result<(), VirshleError> {
    let vm_server = Server {};
    info!("Serving grpc on {:#?}...", BASE_URL);
    tonic::transport::Server::builder()
        .accept_http1(true)
        .layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::mirror_request())
                .allow_credentials(true)
                .max_age(DEFAULT_MAX_AGE)
                .expose_headers(DEFAULT_EXPOSED_HEADERS)
                .allow_headers(DEFAULT_ALLOW_HEADERS),
        )
        .layer(GrpcWebLayer::new())
        .add_service(VmServiceServer::new(vm_server))
        .serve(BASE_URL.parse().unwrap())
        .await
        .unwrap();
    Ok(())
}

// use crate::VmList;
#[tonic::async_trait]
impl VmService for Server {
    async fn ping(&self, request: Request<()>) -> Result<Response<()>, Status> {
        Ok(Response::new(()))
    }
    // async fn get_vm(&self, request: Request<GetVmArgs>) -> Result<Response<VmList>, Status> {
    //     let GetVmArgs { id, uuid, name } = request.into_inner();
    //     Ok(())
    // }
}
