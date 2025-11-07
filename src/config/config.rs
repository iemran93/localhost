use std::collections::HashMap;
use std::fs;

#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub path: String,
    pub root: String,
    pub index: Vec<String>,
    pub autoindex: bool,
    pub methods: Vec<String>,
    pub cgi: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerConfig {
    pub listen: String,
    pub server_name: Vec<String>,
    pub root: String,
    pub error_pages: HashMap<u16, String>,
    pub client_max_body_size: usize,
    pub locations: Vec<Location>,
    pub conn_timeout: u64,
}

#[derive(Debug)]
pub struct Config {
    pub servers: Vec<ServerConfig>,
}

impl Config {
    pub fn from_file(path: &str) -> Result<Self, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Cannot read config file '{}': {}", path, e))?;

        let mut servers = Vec::new();
        let mut current_server: Option<ServerConfig> = None;
        let mut current_location: Option<Location> = None;

        for (line_num, line) in content.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            if line.trim() == "server {" {
                if current_server.is_some() {
                    return Err(format!("Line {}: Nested server block", line_num + 1));
                }
                current_server = Some(ServerConfig {
                    listen: "".to_string(),
                    server_name: vec![],
                    root: "".to_string(),
                    error_pages: HashMap::new(),
                    client_max_body_size: 1_048_576, // 1MB default
                    conn_timeout: 30,                // 30 default
                    locations: vec![],
                });
            } else if line == "}" {
                if let Some(loc) = current_location.take() {
                    if let Some(server) = &mut current_server {
                        server.locations.push(loc);
                    }
                } else if let Some(server) = current_server.take() {
                    if server.listen.is_empty() {
                        return Err(format!(
                            "Line {}: Missing 'listen' in server block",
                            line_num + 1
                        ));
                    }
                    if server.root.is_empty() {
                        return Err(format!(
                            "Line {}: Missing 'root' in server block",
                            line_num + 1
                        ));
                    }
                    servers.push(server);
                } else {
                    return Err(format!("Line {}: Unexpected '}}'", line_num + 1));
                }
            } else if line.starts_with("location ") {
                if current_location.is_some() {
                    return Err(format!("Line {}: Nested location block", line_num + 1));
                }
                let rest = line["location ".len()..].trim();
                let path = rest.split_whitespace().next().unwrap_or(rest).to_string();
                current_location = Some(Location {
                    path,
                    root: "".to_string(),
                    index: Vec::new(),
                    autoindex: false,
                    methods: vec!["GET".to_string(), "POST".to_string()],
                    cgi: None,
                    redirect: None,
                });
            } else if let Some(server) = &mut current_server {
                if let Some(loc) = &mut current_location {
                    parse_location_directive(loc, line, line_num)?;
                } else {
                    parse_server_directive(server, line, line_num)?;
                }
            }
        }

        if current_server.is_some() || current_location.is_some() {
            return Err("Unclosed server or location block".to_string());
        }

        if servers.is_empty() {
            return Err("No server block found".to_string());
        }

        Ok(Config { servers })
    }
}

fn parse_server_directive(
    server: &mut ServerConfig,
    line: &str,
    line_num: usize,
) -> Result<(), String> {
    let parts: Vec<&str> = line.splitn(2, ' ').collect();
    if parts.len() < 2 {
        return Err(format!(
            "Line {}: Invalid directive: {}",
            line_num + 1,
            line
        ));
    }

    let key = parts[0];
    let value = parts[1].trim_end_matches(';').trim();

    match key {
        "listen" => server.listen = value.to_string(),
        "server_name" => {
            server.server_name = value.split_whitespace().map(|s| s.to_string()).collect();
        }
        "root" => server.root = value.to_string(),
        "connection_timeout" => {
            let secs: u64 = value.parse().map_err(|_| "Invalid timeout")?;
            if secs == 0 {
                return Err("Timeout cannot be 0".to_string());
            }
            server.conn_timeout = secs;
        }
        "client_max_body_size" => {
            let size = parse_size(value)?;
            server.client_max_body_size = size;
        }
        "error_page" => {
            let mut nums_paths = value.split_whitespace();
            let code_str = nums_paths.next().ok_or("Missing error code")?;
            let path = nums_paths.next().ok_or("Missing error page path")?;
            let code: u16 = code_str.parse().map_err(|_| "Invalid error code")?;
            server.error_pages.insert(code, path.to_string());
        }
        _ => return Err(format!("Line {}: Unknown directive: {}", line_num + 1, key)),
    }
    Ok(())
}

fn parse_location_directive(loc: &mut Location, line: &str, line_num: usize) -> Result<(), String> {
    let parts: Vec<&str> = line.splitn(2, ' ').collect();
    if parts.len() < 2 {
        return Err(format!("Line {}: Invalid location directive", line_num + 1));
    }

    let key = parts[0];
    let value = parts[1].trim_end_matches(';').trim();

    match key {
        "root" => loc.root = value.to_string(),
        "index" => {
            loc.index = value.split_whitespace().map(|s| s.to_string()).collect();
        }
        "autoindex" => {
            loc.autoindex = match value {
                "on" => true,
                "off" => false,
                _ => return Err(format!("Line {}: autoindex must be on/off", line_num + 1)),
            };
        }
        "methods" => {
            loc.methods = value.split_whitespace().map(|s| s.to_uppercase()).collect();
        }
        "cgi" => loc.cgi = Some(value.to_string()),
        "redirect" => loc.redirect = Some(value.to_string()),
        _ => {
            return Err(format!(
                "Line {}: Unknown location directive: {}",
                line_num + 1,
                key
            ))
        }
    }
    Ok(())
}

fn parse_size(s: &str) -> Result<usize, String> {
    let s = s.trim().to_lowercase();
    let (num, unit) = if let Some(pos) = s.find(|c: char| c.is_alphabetic()) {
        (&s[..pos], &s[pos..])
    } else {
        (s.as_str(), "")
    };

    let num: usize = num.parse().map_err(|_| "Invalid number in size")?;
    match unit {
        "" | "b" => Ok(num),
        "k" | "kb" => Ok(num * 1024),
        "m" | "mb" => Ok(num * 1024 * 1024),
        "g" | "gb" => Ok(num * 1024 * 1024 * 1024),
        _ => Err(format!("Unknown size unit: {}", unit)),
    }
}
