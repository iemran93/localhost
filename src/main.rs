mod config;
mod request;
mod response;
mod router;
mod server;
mod session;
mod sys;

use config::config::{Config, ServerConfig};
use lazy_static::lazy_static;
use request::request::RequestContext;
use server::server_context::ServerContext;
use std::collections::{hash_map::Entry, HashMap};
use std::io;
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use sys::sys_helper::*;

lazy_static! {
    pub static ref SESSIONS: Mutex<HashMap<String, HashMap<String, String>>> =
        Mutex::new(HashMap::new());
}

const EPOLL_EVENT_INIT: libc::epoll_event = libc::epoll_event { events: 0, u64: 0 };

fn main() -> io::Result<()> {
    let mut timeouts: HashMap<u64, Instant> = HashMap::new();

    let config = Config::from_file("config.conf")
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    println!("config loaded: {:?}", config);

    let epoll_fd = epoll_create()?;
    let mut server_contexts: HashMap<u64, ServerContext> = HashMap::new(); // listener only
    let mut request_contexts: HashMap<u64, RequestContext> = HashMap::new();
    let mut next_key = 100;

    let mut bound_listeners: HashMap<String, TcpListener> = HashMap::new();
    let all_server_configs: Vec<ServerConfig> = config.servers.clone();

    for server_cfg in &config.servers {
        let addr = &server_cfg.listen;

        let listener = match bound_listeners.entry(addr.clone()) {
            Entry::Occupied(e) => e.get().try_clone()?,
            Entry::Vacant(e) => {
                let l = TcpListener::bind(addr)?;
                l.set_nonblocking(true)?;
                e.insert(l).try_clone()?
            }
        };

        let fd = listener.as_raw_fd();
        let key = next_key;
        next_key += 1;

        add_interest(epoll_fd, fd, listener_read_event(key))?;

        server_contexts.insert(key, ServerContext { listener });
    }

    let mut events = vec![EPOLL_EVENT_INIT; 1024];

    loop {
        let n = syscall!(epoll_wait(
            epoll_fd,
            events.as_mut_ptr() as *mut libc::epoll_event,
            1024,
            1000
        ))? as usize;

        for i in 0..n {
            let ev = events[i];
            let key = ev.u64;

            if server_contexts.contains_key(&key) {
                let server_ctx = server_contexts.get(&key).unwrap();
                loop {
                    match server_ctx.listener.accept() {
                        Ok((stream, addr)) => {
                            stream.set_nonblocking(true)?;
                            let client_key = next_key;
                            next_key += 1;
                            let fd = stream.as_raw_fd();
                            add_interest(epoll_fd, fd, listener_read_event(client_key))?;

                            let mut req_ctx = RequestContext::new(stream);
                            req_ctx.all_server_configs = all_server_configs.clone();
                            request_contexts.insert(client_key, req_ctx);
                            println!("new client: {} → key {}", addr, client_key);
                            timeouts.insert(client_key, Instant::now());
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                        Err(e) => {
                            eprintln!("accept error: {}", e);
                            break;
                        }
                    }
                }

                modify_interest(
                    epoll_fd,
                    server_ctx.listener.as_raw_fd(),
                    listener_read_event(key),
                )?;
            } else if let Some(req_ctx) = request_contexts.get_mut(&key) {
                if ev.events & libc::EPOLLIN as u32 != 0 {
                    if let Err(e) = req_ctx.read_cb(key, epoll_fd) {
                        eprintln!("read error: {}", e);
                        request_contexts.remove(&key);
                    }
                } else if ev.events & libc::EPOLLOUT as u32 != 0 {
                    if let Err(e) = req_ctx.write_cb(key, epoll_fd) {
                        eprintln!("write error: {}", e);
                    }
                    request_contexts.remove(&key);
                }
            }
        }

        let now = Instant::now();
        let mut to_remove = Vec::new();
        for (&key, &start) in &timeouts {
            if let Some(req) = request_contexts.get(&key) {
                if let Some(cfg) = &req.server_config {
                    if now - start > Duration::from_secs(cfg.conn_timeout) {
                        to_remove.push(key);
                    }
                }
            }
        }
        for key in to_remove {
            if let Some(req) = request_contexts.remove(&key) {
                let fd = req.stream.as_raw_fd();
                let _ = req.stream.shutdown(std::net::Shutdown::Both);
                let _ = remove_interest(epoll_fd, fd);
                unsafe {
                    libc::close(fd);
                }
                std::mem::forget(req.stream);
                println!("Force closed timeout key: {}", key);
            }
            timeouts.remove(&key);
        }
    }
}
