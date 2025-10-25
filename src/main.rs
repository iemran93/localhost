mod request;
mod response;
mod sys;

use request::request::*;
use std::collections::HashMap;
use std::io;
use std::net::TcpListener;
use std::os::unix::io::AsRawFd;
use sys::sys_helper::*;

fn main() -> io::Result<()> {
    let mut request_contexts: HashMap<u64, RequestContext> = HashMap::new();
    let mut events: Vec<libc::epoll_event> = Vec::with_capacity(1024);
    let mut key = 100;

    // Multiple listeners
    let listeners = vec![
        TcpListener::bind("127.0.0.1:8000")?,
        TcpListener::bind("127.0.0.1:3000")?,
    ];

    let epoll_fd = epoll_create().expect("can create epoll queue");

    // Register all listeners with unique keys
    let mut listener_keys = Vec::new();
    for listener in &listeners {
        listener.set_nonblocking(true)?;
        let fd = listener.as_raw_fd();
        add_interest(epoll_fd, fd, listener_read_event(key))?;
        listener_keys.push((key, fd));
        key += 1;
    }

    loop {
        println!("requests in flight: {}", request_contexts.len());
        events.clear();
        let res = match syscall!(epoll_wait(
            epoll_fd,
            events.as_mut_ptr() as *mut libc::epoll_event,
            1024,
            1000 as libc::c_int,
        )) {
            Ok(v) => v,
            Err(e) => panic!("error during epoll wait: {}", e),
        };

        unsafe { events.set_len(res as usize) };

        for ev in &events {
            let current_key = ev.u64;

            // Check if this is a listener (keys 100, 101)
            if let Some((_, listener_fd)) = listener_keys.iter().find(|&&(k, _)| k == current_key) {
                let listener = listeners
                    .iter()
                    .find(|l| l.as_raw_fd() == *listener_fd)
                    .unwrap();
                match listener.accept() {
                    Ok((stream, addr)) => {
                        stream.set_nonblocking(true)?;
                        println!("new client: {}", addr);
                        key += 1;
                        add_interest(epoll_fd, stream.as_raw_fd(), listener_read_event(key))?;
                        request_contexts.insert(key, RequestContext::new(stream));
                    }
                    Err(e) => eprintln!("couldn't accept: {}", e),
                };
                modify_interest(epoll_fd, *listener_fd, listener_read_event(current_key))?;
            }
            // Client handling (keys >= 102)
            else {
                let mut to_delete = None;
                if let Some(context) = request_contexts.get_mut(&current_key) {
                    let events: u32 = ev.events;
                    match events {
                        // data ready to read
                        v if v as i32 & libc::EPOLLIN == libc::EPOLLIN => {
                            context.read_cb(current_key, epoll_fd)?;
                        }
                        // socket ready to write
                        v if v as i32 & libc::EPOLLOUT == libc::EPOLLOUT => {
                            println!("write to {}", current_key);
                            context.write_cb(current_key, epoll_fd)?;
                            to_delete = Some(current_key);
                        }
                        v => println!("unexpected events: {}", v),
                    };
                }
                if let Some(key) = to_delete {
                    request_contexts.remove(&key);
                }
            }
        }
    }
}
