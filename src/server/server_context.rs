// per-server state (root, routes, ...)
use crate::config::config::ServerConfig;
use std::net::TcpListener;

pub struct ServerContext {
    pub config: ServerConfig,
    pub listener: TcpListener,
}
