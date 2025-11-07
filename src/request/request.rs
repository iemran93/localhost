use super::body::*;
use super::headers::*;
use super::request_line::*;
use crate::config::config::ServerConfig;
use crate::response::response::*;
use crate::router::router::*;
use crate::session::session::*;
use crate::sys::sys_helper::*;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::io::prelude::*;
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::path::Path;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug)]
pub struct RequestContext {
    pub stream: TcpStream,
    pub state: ParserState,
    pub buf: Vec<u8>,
    pub request_line: RequestLine,
    pub headers: Headers,
    pub body: Vec<u8>,
    pub server_config: Option<ServerConfig>,
    pub cookies: HashMap<String, String>,
    pub all_server_configs: Vec<ServerConfig>,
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
            cookies: HashMap::new(),
            all_server_configs: vec![],
        }
    }

    pub fn read_cb(&mut self, key: u64, epoll_fd: RawFd) -> io::Result<()> {
        loop {
            let mut tmp = [0u8; 4096];
            match self.stream.read(&mut tmp) {
                Ok(0) => {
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
            modify_interest(epoll_fd, self.stream.as_raw_fd(), listener_read_event(key))?;
            return Ok(());
        }

        Ok(())
    }

    pub fn parse(&mut self) -> Result<usize, String> {
        let mut total_bytes_parsed: usize = 0;
        loop {
            match self.state {
                ParserState::Init => {
                    match self.request_line.parse(&self.buf[total_bytes_parsed..]) {
                        Ok(bc) => {
                            if bc == 0 {
                                break;
                            }
                            total_bytes_parsed += bc;
                            self.state = ParserState::ParseHeader
                        }
                        Err(err) => return Err(err),
                    }
                }
                ParserState::ParseHeader => {
                    match self.headers.parse(&self.buf[total_bytes_parsed..]) {
                        Err(err) => return Err(err),
                        Ok((bc, done)) => {
                            total_bytes_parsed += bc;
                            if done {
                                // check and set cookies
                                if let Some(cookie_str) = self.headers.0.get("cookie") {
                                    self.cookies = cookie_str
                                        .split(';')
                                        .map(|s| s.trim().splitn(2, '=').collect::<Vec<_>>())
                                        .filter(|p| p.len() == 2)
                                        .map(|p| (p[0].to_string(), p[1].to_string()))
                                        .collect();
                                }
                                // check content length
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
                        let remaining = self.buf.len() - total_bytes_parsed;
                        let to_read = cont_len - self.body.len();
                        let read = remaining.min(to_read);
                        self.body.extend_from_slice(
                            &self.buf[total_bytes_parsed..total_bytes_parsed + read],
                        );
                        if self.body.len() == cont_len {
                            self.state = ParserState::Done;
                            break;
                        }
                        total_bytes_parsed += read;
                        if self.state != ParserState::Done {
                            break;
                        }
                    } else {
                        self.state = ParserState::Done;
                        break;
                    }
                }
                ParserState::parseChunkedBody => {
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
                ParserState::Done => return Err("Trying to read data in done state!".to_string()),
            }
        }
        self.buf.drain(..total_bytes_parsed);
        Ok(total_bytes_parsed)
    }

    pub fn write_cb(&mut self, key: u64, epoll_fd: RawFd) -> io::Result<()> {
        let host = self.headers.0.get("host").map(|s| s.as_str()).unwrap_or("");
        let path = &self.request_line.target;
        let method = &self.request_line.method;

        let server_cfg = self
            .all_server_configs
            .iter()
            .find(|cfg| {
                cfg.server_name.is_empty() || cfg.server_name.iter().any(|name| name == host)
            })
            .cloned()
            .unwrap_or_else(|| self.all_server_configs[0].clone());
        self.server_config = Some(server_cfg.clone());

        println!("write_cb() triggered!");
        println!("Requested path: {}", path);
        println!("Host: {}", host);
        println!("Path: {}", path);
        println!("Method: {}", method);
        println!("Server root: {}", server_cfg.root);

        // session logic
        let session_id = if let Some(cookie) = self.cookies.get("session_id") {
            cookie.clone()
        } else {
            create_session()
        };

        let set_cookie = if self.cookies.get("session_id").is_none() {
            format!(
                "Set-Cookie: session_id={}; Path=/; HttpOnly; SameSite=Lax\r\n",
                session_id
            )
        } else {
            "".to_string()
        };

        // fro session demo
        if path == "/session" {
            let mut session_data = get_session_data(&session_id).unwrap_or_default();
            let visits = session_data
                .entry("visits".to_string())
                .or_insert("0".to_string());
            *visits = (visits.parse::<u32>().unwrap() + 1).to_string();
            update_session(&session_id, session_data);

            return self.serve_session(&server_cfg, &set_cookie, &session_id);
        }

        let action = find_route(&server_cfg, host, path, method);
        let path_owned = path.to_string();

        match action {
            RouteAction::Cgi(s, b) => self.run_cgi(&s, &b, &server_cfg, &set_cookie)?,
            RouteAction::Upload if method == "POST" => {
                self.serve_upload(&server_cfg, &set_cookie)?
            }
            _ => {
                if method == "POST" {
                    self.serve_post(&path_owned, &server_cfg, &set_cookie)?
                } else if method == "DELETE" {
                    self.serve_delete(&path_owned, &server_cfg, &set_cookie)?
                } else {
                    match action {
                        RouteAction::ServeFile(p) if method == "GET" => {
                            self.serve_file(&p, &server_cfg, &set_cookie)?
                        }
                        RouteAction::Autoindex(d) if method == "GET" => {
                            self.serve_autoindex(&d, &server_cfg, &set_cookie)?
                        }
                        RouteAction::Redirect(t) => self.send_redirect(&t, &set_cookie)?,
                        RouteAction::Error(code) => {
                            self.send_error(code, &server_cfg, &set_cookie)?
                        }
                        _ => self.send_error(405, &server_cfg, &set_cookie)?,
                    }
                }
            }
        }
        self.stream.shutdown(std::net::Shutdown::Both)?;
        remove_interest(epoll_fd, self.stream.as_raw_fd())?;
        Ok(())
    }

    fn serve_post(&mut self, path: &str, cfg: &ServerConfig, set_cookie: &str) -> io::Result<()> {
        let body_len = self.body.len();
        println!("serve POST");
        if body_len > cfg.client_max_body_size {
            return self.send_error(413, cfg, &set_cookie);
        }
        let upload_dir = PathBuf::from("./uploads");
        fs::create_dir_all(&upload_dir)?;
        let filename = Path::new(path)
            .file_name()
            .unwrap_or(std::ffi::OsStr::new("upload.bin"))
            .to_string_lossy()
            .to_string();
        let upload_path = upload_dir.join(filename);
        fs::write(&upload_path, &self.body)?;
        let mut resp = "HTTP/1.1 201 Created\r\nContent-Length: 0\r\n".to_string();
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn serve_delete(&mut self, path: &str, cfg: &ServerConfig, set_cookie: &str) -> io::Result<()> {
        println!("serve DELETE");
        let full_path = PathBuf::from(&cfg.root).join(path.strip_prefix('/').unwrap_or(path));
        if full_path.exists() && full_path.is_file() {
            fs::remove_file(&full_path)?;
            let mut resp = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_string();
            if !set_cookie.is_empty() {
                resp.push_str(set_cookie);
            }
            resp.push_str("\r\n");
            self.stream.write_all(resp.as_bytes())?;
        } else {
            return self.send_error(404, cfg, &set_cookie);
        }
        Ok(())
    }

    fn serve_file(&mut self, path: &Path, cfg: &ServerConfig, set_cookie: &str) -> io::Result<()> {
        println!("serve file");
        let mut file = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(_) => return self.send_error(404, cfg, &set_cookie),
        };
        let mut contents = Vec::new();
        file.read_to_end(&mut contents)?;
        let mut resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n", contents.len());
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        self.stream.write_all(resp.as_bytes())?;
        self.stream.write_all(&contents)?;
        Ok(())
    }

    fn serve_autoindex(
        &mut self,
        dir: &Path,
        cfg: &ServerConfig,
        set_cookie: &str,
    ) -> io::Result<()> {
        println!("serve autoindex");
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return self.send_error(404, cfg, &set_cookie),
        };
        let mut entries_vec = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        entries_vec.sort();

        let mut html = "<html><body><ul>".to_string();
        for entry in entries_vec {
            html.push_str(&format!("<li><a href=\"{}\">{}</a></li>", entry, entry));
        }
        html.push_str("</ul></body></html>");

        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n",
            html.len(),
        );
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        resp.push_str(&html);
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn send_redirect(&mut self, target: &str, set_cookie: &str) -> io::Result<()> {
        println!("redirect");
        let mut resp = format!("HTTP/1.1 301 Moved Permanently\r\nLocation: {}\r\n", target);
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");

        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn serve_session(
        &mut self,
        cfg: &ServerConfig,
        set_cookie: &str,
        session_id: &str,
    ) -> io::Result<()> {
        println!("serve session");
        let mut session_data: HashMap<String, String> = HashMap::new();
        if let Some(sd) = get_session_data(session_id) {
            session_data = sd;
        }

        let html = session_success(&session_id, &session_data);

        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n",
            html.len(),
        );
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        resp.push_str(&html);
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn serve_upload(&mut self, cfg: &ServerConfig, set_cookie: &str) -> io::Result<()> {
        // check body size
        if self.body.len() > cfg.client_max_body_size {
            return self.send_error(413, cfg, set_cookie);
        }

        // check content-type
        let empty_str = "".to_string();
        let ct = self.headers.0.get("content-type").unwrap_or(&empty_str);
        if !ct.starts_with("multipart/form-data") {
            return self.send_error(400, cfg, set_cookie);
        }

        let boundary = ct.split("boundary=").nth(1).unwrap_or("").trim();
        if boundary.is_empty() {
            return self.send_error(400, cfg, set_cookie);
        }

        let boundary_start = format!("--{}", boundary);
        let boundary_end = format!("--{}--", boundary);
        let boundary_start = boundary_start.as_bytes();
        let boundary_end = boundary_end.as_bytes();

        let mut position = 0;
        let body_bytes = &self.body;

        let mut filename = String::new();
        let mut part_body: Vec<_> = vec![];

        while position < body_bytes.len() {
            if body_bytes[position..].starts_with(boundary_start) {
                position += boundary_start.len();
                if body_bytes[position..].starts_with(b"\r\n") {
                    position += 2; // Skip \r\n
                } else if body_bytes[position..].starts_with(b"\n") {
                    position += 1; // Skip \n
                }

                // Parse headers
                let mut part_headers = HashMap::new();
                loop {
                    let line_end = body_bytes[position..]
                        .iter()
                        .position(|&b| b == b'\n')
                        .unwrap_or(0);
                    let line = String::from_utf8_lossy(&body_bytes[position..position + line_end])
                        .trim()
                        .to_string();
                    position += line_end + 1; // Skip line + \n

                    if line.is_empty() {
                        break; // End of headers
                    }
                    if let Some((key, value)) = line.split_once(':') {
                        part_headers.insert(key.trim().to_lowercase(), value.trim().to_string());
                    }
                }

                // Extract filename from disposition
                filename = "upload.bin".to_string();
                if let Some(disp) = part_headers.get("content-disposition") {
                    if let Some(f) = disp.split("filename=\"").nth(1) {
                        filename = f.split('"').next().unwrap_or("upload.bin").to_string();
                    }
                }

                // Collect part body
                part_body = Vec::new();
                while !body_bytes[position..].starts_with(boundary_start)
                    && !body_bytes[position..].starts_with(boundary_end)
                {
                    part_body.push(body_bytes[position]);
                    position += 1;
                }

                // Save file
                let upload_dir = PathBuf::from("./uploads");
                fs::create_dir_all(&upload_dir)?;
                let upload_path = upload_dir.join(&filename);
                fs::write(upload_path, &part_body)?;

                // Skip to next part
                if body_bytes[position..].starts_with(boundary_end) {
                    break;
                }
            } else {
                position += 1;
            }
        }

        let success_html = upload_success(&filename, part_body.len());
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n",
            success_html.len()
        );
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        resp.push_str(&success_html);
        self.stream.write_all(resp.as_bytes())?;

        Ok(())
    }

    fn send_error(&mut self, code: u16, cfg: &ServerConfig, set_cookie: &str) -> io::Result<()> {
        println!("send error {:?}", code);
        let (status, default_msg) = match code {
            400 => ("Bad Request", "Invalid request"),
            404 => ("Not Found", "File not found"),
            403 => ("Forbidden", "Access denied"),
            405 => ("Method Not Allowed", "Method not allowed"),
            413 => ("Payload Too Large", "Upload too big"),
            500 => ("Internal Server Error", "Server error"),
            _ => ("Error", "Unknown error"),
        };

        let body = if let Some(page) = cfg.error_pages.get(&code) {
            let full_path = if page.starts_with('/') {
                format!("{}{}", cfg.root, page)
            } else {
                page.clone()
            };
            std::fs::read_to_string(&full_path).unwrap_or(default_msg.to_string())
        } else {
            default_msg.to_string()
        };

        let mut resp = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: text/html\r\nContent-Length: {}\r\n",
            code,
            status,
            body.len(),
        );
        if !set_cookie.is_empty() {
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\n");
        resp.push_str(&body);
        self.stream.write_all(resp.as_bytes())?;
        Ok(())
    }

    fn run_cgi(
        &mut self,
        script: &Path,
        cgi_bin: &str,
        cfg: &ServerConfig,
        set_cookie: &str,
    ) -> io::Result<()> {
        println!("run cgi");
        let mut child = Command::new(cgi_bin)
            .arg(script.to_str().unwrap())
            .env("REQUEST_METHOD", &self.request_line.method)
            .env("PATH_INFO", &self.request_line.target)
            .env("CONTENT_LENGTH", self.body.len().to_string())
            .env(
                "HTTP_HOST",
                self.headers.0.get("host").unwrap_or(&"".to_string()),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&self.body)?;
        }

        let output = child.wait_with_output()?;
        if !output.status.success() {
            return self.send_error(500, cfg, set_cookie);
        }

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        println!("stdout from cgi {:?}", stdout);
        println!("stdout bytes: {:?}", stdout.as_bytes());
        let (headers, body): (&str, &str) = {
            let bytes = stdout.as_bytes();
            if bytes.starts_with(b"\n") {
                ("", &stdout[1..])
            } else if let Some(pos) = stdout.find("\r\n\r\n") {
                (&stdout[..pos], &stdout[pos + 4..])
            } else if let Some(pos) = stdout.find("\n\n") {
                (&stdout[..pos], &stdout[pos + 2..])
            } else {
                return self.send_error(500, cfg, set_cookie);
            }
        };

        println!("body before trim: {:?}", body);
        println!("body before trim bytes: {:?}", body.as_bytes());
        let body = if body.ends_with('\n') {
            &body[..body.len() - 1]
        } else {
            body
        };
        println!("body after trim: {:?}", body);
        println!("body after trim len: {}", body.len());
        println!("body after trim bytes: {:?}", body.as_bytes());

        let mut resp = "HTTP/1.1 200 OK\r\n".to_string();
        resp.push_str(headers);
        if !set_cookie.is_empty() {
            resp.push_str("\r\n");
            resp.push_str(set_cookie);
        }
        resp.push_str("\r\nContent-Length: ");
        resp.push_str(&body.len().to_string());
        resp.push_str("\r\n\r\n");
        self.stream.write_all(resp.as_bytes())?;
        self.stream.write_all(body.as_bytes())?;
        Ok(())
    }
}
