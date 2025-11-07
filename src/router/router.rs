use crate::config::config::{Location, ServerConfig};
use std::path::PathBuf;

#[derive(Debug)]
pub enum RouteAction {
    ServeFile(PathBuf),
    Autoindex(PathBuf),
    Upload,
    Session,
    Cgi(PathBuf, String),
    Redirect(String),
    Error(u16),
}

pub fn find_route(server_cfg: &ServerConfig, host: &str, path: &str, method: &str) -> RouteAction {
    println!("Server config: {:?}", server_cfg);

    if !server_cfg.server_name.is_empty() && !server_cfg.server_name.contains(&host.to_string()) {
        return RouteAction::Error(421);
    }

    let location = match find_best_location(&server_cfg.locations, path) {
        Some(loc) => loc,
        None => return RouteAction::Error(404),
    };

    if !location
        .methods
        .iter()
        .any(|m| m.to_uppercase() == method.to_uppercase())
    {
        return RouteAction::Error(405);
    }

    if location.path == "/session" && method == "GET" {
        return RouteAction::Session;
    }
    if location.path == "/upload" && method == "POST" {
        return RouteAction::Upload;
    }

    let root = if !location.root.is_empty() {
        &location.root
    } else {
        &server_cfg.root
    };

    let mut full_path = PathBuf::from(root);
    let relative = path.strip_prefix(&location.path).unwrap_or("");
    full_path.push(relative.strip_prefix('/').unwrap_or(relative));

    if let Some(target) = &location.redirect {
        return RouteAction::Redirect(target.clone());
    }

    if let Some(cgi_bin) = &location.cgi {
        if path.ends_with(".py") || path.contains(".py/") {
            return RouteAction::Cgi(full_path, cgi_bin.clone());
        }
    }

    if full_path.is_dir() {
        for index in &location.index {
            let index_path = full_path.join(index);
            if index_path.is_file() {
                return RouteAction::ServeFile(index_path);
            }
        }

        if location.autoindex {
            return RouteAction::Autoindex(full_path);
        } else {
            return RouteAction::Error(403);
        }
    }

    if full_path.is_file() {
        RouteAction::ServeFile(full_path)
    } else {
        RouteAction::Error(404)
    }
}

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
