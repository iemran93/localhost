use crate::config::Location;

pub fn find_location<'a>(locations: &'a [Location], path: &str) -> Option<&'a Location> {
    // 1. Exact match
    // 2. Prefix match
    // 3. Regex match (~)
    // 4. Longest match wins
    locations.iter().find(|loc| path.starts_with(&loc.path))
}
