use super::body::*;
use super::headers::*;
use super::request_line::*;
use crate::config::config::ServerConfig;
use crate::router::router::*;
use crate::sys::sys_helper::*;
use std::io;
use std::io::prelude::*;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::path::Path;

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
        loop {
            let mut tmp = [0u8; 4096];
            match self.stream.read(&mut tmp) {
                Ok(0) => {
                    // EOF
                    println!("EOF received");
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
                            println!("Parse error: {}", err);
                            return Err(io::Error::new(io::ErrorKind::InvalidData, err));
                        }
                    }
                    if self.state == ParserState::Done {
                        println!("Parsing DONE → switch to EPOLLOUT");
                        modify_interest(
                            epoll_fd,
                            self.stream.as_raw_fd(),
                            listener_write_event(key),
                        )?;
                        break;
                    }
                }

                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    break;
                }

                Err(e) => return Err(e),
            }
        }

        if self.state != ParserState::Done {
            modify_interest(epoll_fd, self.stream.as_raw_fd(), listener_write_event(key))?;
            return Ok(());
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
        let server_cfg = self.server_config.as_ref().unwrap().clone();

        let def_hot = "".to_string();
        let host = self.headers.0.get("host").unwrap_or(&def_hot);
        let path = &self.request_line.target;

        println!("write_cb() triggered!");
        println!("Requested path: {}", path);
        println!("Host: {}", host);
        println!("Path: {}", path);
        println!("Server root: {}", server_cfg.root);

        match find_route(&server_cfg, host, path) {
            RouteAction::ServeFile(p) => self.serve_file(&p)?,
            RouteAction::Autoindex(d) => self.serve_autoindex(&d)?,
            RouteAction::Cgi(s, b) => self.run_cgi(&s, &b, &server_cfg)?,
            RouteAction::Redirect(t) => self.send_redirect(&t)?,
            RouteAction::Error(code) => self.send_error(code, &server_cfg)?, // &server_cfg
        }

        self.stream.shutdown(std::net::Shutdown::Both)?;
        remove_interest(epoll_fd, self.stream.as_raw_fd())?;
        Ok(())
    }

    fn serve_file(&mut self, path: &Path) -> io::Result<()> {
        println!("serve file");
        let mut file = std::fs::File::open(path)?;
        let mut contents = Vec::new();
        file.read_to_end(&mut contents)?;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            contents.len()
        );
        self.stream.write_all(resp.as_bytes())?;
        self.stream.write_all(&contents)?;
        Ok(())
    }

    fn serve_autoindex(&mut self, dir: &Path) -> io::Result<()> {
        println!("serve autoindex");
        let mut entries = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        entries.sort();

        let mut html = "<html><body><ul>".to_string();
        for entry in entries {
            html.push_str(&format!("<li><a href=\"{}\">{}</a></li>", entry, entry));
        }
        html.push_str("</ul></body></html>");

        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
            html.len(),
            html
        );
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn send_redirect(&mut self, target: &str) -> io::Result<()> {
        println!("redirect");
        let resp = format!(
            "HTTP/1.1 301 Moved Permanently\r\nLocation: {}\r\n\r\n",
            target
        );
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn send_error(&mut self, code: u16, cfg: &ServerConfig) -> io::Result<()> {
        println!("send error {:?}", code);
        let (status, default_msg) = match code {
            404 => ("Not Found", "File not found"),
            403 => ("Forbidden", "Access denied"),
            405 => ("Method Not Allowed", "Method not allowed"),
            413 => ("Payload Too Large", "Upload too big"),
            500 => ("Internal Server Error", "Server error"),
            _ => ("Error", "Unknown error"),
        };

        let body = if let Some(page) = cfg.error_pages.get(&code) {
            std::fs::read_to_string(page).unwrap_or(default_msg.to_string())
        } else {
            default_msg.to_string()
        };

        let resp = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{}",
            code,
            status,
            body.len(),
            body
        );
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn run_cgi(
        &mut self,
        script: &Path,
        cgi_bin: &str,
        server_cfg: &ServerConfig,
    ) -> io::Result<()> {
        println!("run cgi");
        // fork + execute
        self.send_error(501, server_cfg)
    }
}
