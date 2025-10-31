use super::body::*;
use super::headers::*;
use super::request_line::*;
use crate::config::config::ServerConfig;
use crate::response::response::*;
use crate::router::router::*;
use crate::sys::sys_helper::*;
use std::io;
use std::io::prelude::*;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};

#[derive(Debug)]
pub struct RequestContext {
    pub stream: TcpStream,
    pub state: ParserState,
    pub buf: Vec<u8>,
    pub request_line: RequestLine,
    pub headers: Headers,
    pub body: Vec<u8>,
    pub server_config: Option<ServerConfig>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParserState {
    Init,
    ParseHeader,
    Done,
    ParseBody,
    parseChunkedBody,
}
impl RequestContext {
    pub fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            buf: vec![],
            state: ParserState::Init,
            request_line: RequestLine::new(),
            headers: Headers::new(),
            body: vec![],
            server_config: None,
        }
    }

    pub fn read_cb(&mut self, key: u64, epoll_fd: RawFd) -> io::Result<()> {
        while self.state != ParserState::Done {
            let mut tmp = [0u8; 4069];
            match self.stream.read(&mut tmp) {
                Ok(0) => {
                    // client close connection
                    //EOF
                    println!("EOF");
                    if self.state == ParserState::Done {
                        modify_interest(
                            epoll_fd,
                            self.stream.as_raw_fd(),
                            listener_write_event(key),
                        )?;
                    } else {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "EOF before complete request",
                        ));
                    }
                    break;
                }
                Ok(n) => {
                    if let Ok(data) = std::str::from_utf8(&tmp[..n]) {
                        println!("reading: {}", data);
                    }
                    self.buf.extend_from_slice(&tmp[..n]);
                    match self.parse() {
                        Ok(_) => {}
                        Err(err) => {
                            println!("error while parse: {}", err);
                            return Err(io::Error::new(io::ErrorKind::InvalidData, err));
                        }
                    }
                    println!(
                        "after parse: {:?}\n{:?}\n{:?}\n",
                        self.state,
                        self.headers,
                        String::from_utf8_lossy(&self.body)
                    );
                    if self.state == ParserState::Done {
                        modify_interest(
                            epoll_fd,
                            self.stream.as_raw_fd(),
                            listener_write_event(key),
                        )?;
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    return Err(e);
                }
            };
        }
        if self.state != ParserState::Done {
            let server_cfg = self.server_config.as_ref().unwrap();
            let def_host = "".to_string();
            let host = self.headers.0.get("host").unwrap_or(&def_host);

            // match server name
            if !server_cfg.server_name.is_empty() && !server_cfg.server_name.contains(host) {
                // 421 or 404 response
            }

            // match location by path
            let location = find_location(&server_cfg.locations, &self.request_line.target);
            modify_interest(epoll_fd, self.stream.as_raw_fd(), listener_read_event(key))?;
        }
        Ok(())
    }

    pub fn parse(&mut self) -> Result<usize, String> {
        let mut total_bytes_parsed: usize = 0;
        loop {
            match self.state {
                ParserState::Init => {
                    // parsing request line
                    match self.request_line.parse(&self.buf[total_bytes_parsed..]) {
                        Ok(bc) => {
                            if bc == 0 {
                                // need more data
                                break;
                            }
                            total_bytes_parsed += bc;
                            self.state = ParserState::ParseHeader
                        }
                        Err(err) => return Err(err),
                    }
                }
                ParserState::ParseHeader => {
                    // parsing header(filed lines)
                    match self.headers.parse(&self.buf[total_bytes_parsed..]) {
                        Err(err) => return Err(err),
                        Ok((bc, done)) => {
                            total_bytes_parsed += bc;
                            if done {
                                // done parsing headers (got the CRLF end)
                                if let Some(_) = self.headers.0.get("content-length") {
                                    self.state = ParserState::ParseBody;
                                } else if let Some(te) = self.headers.0.get("transfer-encoding") {
                                    if te.trim() == "chunked" {
                                        self.state = ParserState::parseChunkedBody;
                                    }
                                } else {
                                    self.state = ParserState::Done;
                                    break;
                                }
                            } else {
                                // need more data
                                break;
                            }
                        }
                    }
                }
                ParserState::ParseBody => {
                    if let Some(cont_len_s) = self.headers.0.get("content-length") {
                        let cont_len = match cont_len_s.parse::<usize>() {
                            Ok(cont_len) => cont_len,
                            Err(_) => return Err(format!("Invalid Content Length")),
                        };
                        if cont_len == 0 {
                            self.state = ParserState::Done;
                            break;
                        }
                        let remaining = std::cmp::min(
                            cont_len - self.body.len(),
                            self.buf[total_bytes_parsed..].len(),
                        );
                        self.body.extend_from_slice(
                            &&self.buf[total_bytes_parsed..total_bytes_parsed + remaining],
                        );
                        if self.body.len() == cont_len {
                            self.state = ParserState::Done;
                        }
                        total_bytes_parsed += remaining;
                        break;
                    } else {
                        self.state = ParserState::Done;
                        break;
                    }
                }
                ParserState::parseChunkedBody => {
                    // parse chunked body
                    println!(
                        "data to chunky {:?}",
                        String::from_utf8_lossy(&self.buf[total_bytes_parsed..])
                    );
                    match parse_chunked_body(&self.buf[total_bytes_parsed..]) {
                        Ok((bc, body, done)) => {
                            println!(
                                "\n body from parsing chunk {:?}",
                                String::from_utf8_lossy(&body)
                            );
                            self.body.extend_from_slice(&body);
                            total_bytes_parsed += bc;
                            if done {
                                self.state = ParserState::Done;
                                break;
                            } else {
                                break;
                            }
                        }
                        Err(err) => return Err(err),
                    }
                }
                ParserState::Done => return Err("Trying to read data in done stata!".to_string()),
            }
        }
        self.buf.drain(..total_bytes_parsed);
        Ok(total_bytes_parsed)
    }

    pub fn write_cb(&mut self, key: u64, epoll_fd: RawFd) -> io::Result<()> {
        println!("write_cb to {}", key);
        match self.stream.write(HTTP_RESP) {
            Ok(_) => println!("answered from request {}", key),
            Err(e) => eprintln!("could not answer to request {}, {}", key, e),
        };
        self.stream.shutdown(std::net::Shutdown::Both)?;
        let fd = self.stream.as_raw_fd();
        remove_interest(epoll_fd, fd)?;
        // close(fd);
        Ok(())
    }
}
