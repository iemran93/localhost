use std::collections::HashMap;

pub fn upload_success(file_name: &str, size: usize) -> String {
    format!(
        r#"<html><head>
    <link rel="stylesheet" href="./style.css" />
        </head><body>
    <h1>Upload Successful!</h1>
    <p>File saved as: {:?}</p>
    <p>Size: {:?} bytes</p>
    </body></html>"#,
        file_name, size
    )
}

pub fn session_success(session_id: &str, sesstion_data: &HashMap<String, String>) -> String {
    let mut html = format!(
        r#"<html><head><link rel="stylesheet" href="./style.css"/></head><body><h3>{}</h3><ul>"#,
        session_id
    );
    for (key, value) in sesstion_data {
        html.push_str(&format!("<li>{}: {}</li>", key, value));
    }
    html.push_str("</ul></body></html>");
    html
}
