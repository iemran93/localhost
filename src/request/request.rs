use super::request_line::*;
use crate::response::response::*;
use crate::sys::sys_helper::*;
use std::collections::HashMap;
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
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParserState {
    Init,
    ParseHeader,
    Done,
    ParseBody,
}

impl RequestContext {
    pub fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            buf: vec![],
            state: ParserState::Init,
            request_line: RequestLine::new(),
            headers: HashMap::new(),
            body: vec![],
        }
    }

    pub fn read_cb(&mut self, key: u64, epoll_fd: RawFd) -> io::Result<()> {
        while self.state != ParserState::Done {
            let mut tmp = [0u8; 4069];
            match self.stream.read(&mut tmp) {
                Ok(0) => {
                    //EOF
                    println!("EOF");
                    return Ok(());
                }
                Ok(n) => {
                    if let Ok(data) = std::str::from_utf8(&tmp[..n]) {
                        println!("reading: {}", data);
                    }
                    self.buf.extend_from_slice(&tmp[..n]);
                    match self.parse() {
                        Ok(n) => n,
                        Err(err) => {
                            println!("error while parse: {}", err);
                            return Err(io::Error::new(io::ErrorKind::InvalidData, err));
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    return Err(e);
                }
            };
        }
        modify_interest(epoll_fd, self.stream.as_raw_fd(), listener_read_event(key))?;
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
                            total_bytes_parsed += bc + 2;
                            self.state = ParserState::ParseHeader
                        }
                        Err(err) => return Err(err),
                    }
                }
                ParserState::ParseHeader => {
                    // parsing header(filed lines)
                }
                ParserState::ParseBody => {
                    break;
                }
                ParserState::Done => return Err("Trying to read data in done stata!".to_string()),
            }
        }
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
