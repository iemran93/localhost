pub fn upload_success(file_name: &str, size: usize) -> String {
    format!(
        r#"<html><body>
    <h1>Upload Successful!</h1>
    <p>File saved as: {:?}</p>
    <p>Size: {:?} bytes</p>
    </body></html>"#,
        file_name, size
    )
}
