use chrono::prelude::*;
use std::collections::HashMap;

pub fn get_session_data(id: &str) -> Option<HashMap<String, String>> {
    let sessions = crate::SESSIONS.lock().unwrap();
    sessions.get(id).cloned()
}

pub fn create_session() -> String {
    let id = uuid::Uuid::new_v4().to_string();
    let mut sessions = crate::SESSIONS.lock().unwrap();
    let mut session_data: HashMap<String, String> = HashMap::new();
    let formatted_utc_time = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();
    session_data.insert(String::from("created"), formatted_utc_time);
    sessions.insert(id.clone(), session_data);
    id
}

pub fn update_session(id: &str, data: HashMap<String, String>) {
    let mut sessions = crate::SESSIONS.lock().unwrap();
    sessions.insert(id.to_string(), data);
}
