use crate::config::config::{Location, ServerConfig};
use std::path::PathBuf;

#[derive(Debug)]
pub enum RouteAction {
    ServeFile(PathBuf),   // Static file
    Autoindex(PathBuf),   // List directory
    Cgi(PathBuf, String), // Run CGI (file, cgi_bin)
    Redirect(String),     // 301 redirect
    Error(u16),           // 404, 403, etc.
}

pub fn find_route(server_cfg: &ServerConfig, host: &str, path: &str, method: &str) -> RouteAction {
    println!("Server config: {:?}", server_cfg);
    // 1. Match server_name
    if !server_cfg.server_name.is_empty() && !server_cfg.server_name.contains(&host.to_string()) {
        return RouteAction::Error(421); // Misdirected Request
    }

    // 2. Find best location
    let location = match find_best_location(&server_cfg.locations, path) {
        Some(loc) => loc,
        None => return RouteAction::Error(404),
    };

    // 3. Check method
    if !location
        .methods
        .iter()
        .any(|m| m.to_uppercase() == method.to_uppercase())
    {
        return RouteAction::Error(405);
    }

    // 4. Build full path
    let root = if !location.root.is_empty() {
        &location.root
    } else {
        &server_cfg.root
    };

    let mut full_path = PathBuf::from(root);
    let relative = path.strip_prefix(&location.path).unwrap_or("");
    full_path.push(relative.strip_prefix('/').unwrap_or(relative));

    // 5. Handle redirect
    if let Some(target) = &location.redirect {
        return RouteAction::Redirect(target.clone());
    }

    // 6. Handle CGI
    if let Some(cgi_bin) = &location.cgi {
        if path.ends_with(".php") || path.contains(".php/") {
            return RouteAction::Cgi(full_path, cgi_bin.clone());
        }
    }

    // 7. Directory → autoindex or index
    if full_path.is_dir() {
        // Try index files FIRST
        for index in &location.index {
            let index_path = full_path.join(index);
            if index_path.is_file() {
                return RouteAction::ServeFile(index_path);
            }
        }

        // No index file → check autoindex
        if location.autoindex {
            return RouteAction::Autoindex(full_path);
        } else {
            return RouteAction::Error(403);
        }
    }

    // 8. File exists?
    if full_path.is_file() {
        RouteAction::ServeFile(full_path)
    } else {
        RouteAction::Error(404)
    }
}

// Longest prefix match
fn find_best_location<'a>(locations: &'a [Location], path: &str) -> Option<&'a Location> {
    let mut best: Option<&Location> = None;
    let mut best_len = 0;

    println!("Trying to match path: {}", path);
    for loc in locations {
        println!("  vs location: '{}'", loc.path);
        if path.starts_with(&loc.path) {
            println!("  → MATCH!");
            let len = loc.path.len();
            if len > best_len {
                best_len = len;
                best = Some(loc);
            }
        }
    }
    best
}
