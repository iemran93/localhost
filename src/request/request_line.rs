#[derive(Debug)]
pub struct RequestLine {
    pub method: String,
    pub target: String,
    pub http_version: String,
}

impl RequestLine {
    pub fn new() -> Self {
        Self {
            method: String::new(),
            target: String::new(),
            http_version: String::new(),
        }
    }

    pub fn parse(&mut self, data: &[u8]) -> Result<usize, String> {
        // convert bytes to str
        let s = match std::str::from_utf8(data) {
            Ok(s) => s,
            Err(_) => return Err("Invalid UTF-8".to_string()),
        };

        if let Some(rl_end) = s.find("\r\n") {
            let rl = &s[..rl_end];
            let rl_parts: Vec<&str> = rl.splitn(3, " ").collect();
            if rl_parts.len() != 3 {
                return Err("Invalid request line len".to_string());
            };

            self.method = rl_parts[0].to_string();
            self.target = rl_parts[1].to_string();

            if let Some(http_version) = rl_parts[2].strip_prefix("HTTP/") {
                self.http_version = http_version.to_string();
            } else {
                return Err("Invalid HTTP version".to_string());
            }
            Ok(rl.len() + 2)
        } else {
            Ok(0)
        }
    }
}
