use super::super::request_line::RequestLine;

#[test]
fn test_valid_request_line() {
    let mut req_line = RequestLine::new();
    let input = b"GET /path HTTP/1.1\r\n".to_vec();
    let result = req_line.parse(&input);

    assert!(result.is_ok(), "Expected Ok, got {:?}", result);
    assert_eq!(result.unwrap(), 20, "Wrong bytes consumed");
    assert_eq!(req_line.method, "GET");
    assert_eq!(req_line.target, "/path");
    assert_eq!(req_line.http_version, "1.1");
}

#[test]
fn test_invalid_utf8() {
    let mut req_line = RequestLine::new();
    let input = vec![0xFF, 0xFE];
    let result = req_line.parse(&input);

    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Invalid UTF-8");
}

#[test]
fn test_invalid_request_line_len() {
    let mut req_line = RequestLine::new();
    let input = b"GET /path\r\n".to_vec();
    let result = req_line.parse(&input);
    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Invalid request line len");
}

#[test]
fn test_invalid_http_version() {
    let mut req_line = RequestLine::new();
    let input = b"GET /path BAD/1.1\r\n".to_vec();
    let result = req_line.parse(&input);
    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Invalid HTTP version");
}

#[test]
fn test_incomplete_request_line() {
    let mut req_line = RequestLine::new();
    let input = b"GET /path HTTP/1.1".to_vec();
    let result = req_line.parse(&input);

    assert!(result.is_ok(), "Expected Ok, got {:?}", result);
    assert_eq!(result.unwrap(), 0, "Expected 0 bytes consumed");
    assert_eq!(req_line.method, "");
    assert_eq!(req_line.target, "");
    assert_eq!(req_line.http_version, "");
}
