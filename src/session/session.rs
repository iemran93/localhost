use std::collections::HashMap;

pub fn get_session_data(id: &str) -> Option<HashMap<String, String>> {
    let sessions = crate::SESSIONS.lock().unwrap();
    sessions.get(id).cloned()
}

pub fn create_session() -> String {
    let id = uuid::Uuid::new_v4().to_string();
    let mut sessions = crate::SESSIONS.lock().unwrap();
    sessions.insert(id.clone(), HashMap::new());
    id
}

pub fn update_session(id: &str, data: HashMap<String, String>) {
    let mut sessions = crate::SESSIONS.lock().unwrap();
    sessions.insert(id.to_string(), data);
}
