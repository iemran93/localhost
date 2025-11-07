// per-server state (root, routes, ...)
use std::net::TcpListener;

pub struct ServerContext {
    pub listener: TcpListener,
}
