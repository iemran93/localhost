// config parser + struct
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Location {
    pub path: String,
    pub root: String,
    pub index: Vec<String>,
    pub autoindex: bool,
    pub methods: Vec<String>,
    pub cgi: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub listen: String, // "127.0.0.1:8000"
    pub server_name: Vec<String>,
    pub root: String,
    pub error_pages: HashMap<u16, String>,
    pub client_max_body_size: usize,
    pub locations: Vec<Location>,
}

#[derive(Debug)]
pub struct Config {
    pub servers: Vec<ServerConfig>,
}

impl Config {
    pub fn from_file(path: &str) -> Result<Self, String> { /* later */
    }
}
