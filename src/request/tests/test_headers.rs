use super::super::headers::Headers;

#[test]
fn test_valid_headers() {
    let mut headers = Headers::new();
    let input = b"Host: example.com\r\nContent-Length: 42\r\n\r\n".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_ok(), "Expected Ok, got {:?}", result);
    let (bytes_consumed, is_complete) = result.unwrap();
    assert_eq!(bytes_consumed, 41, "Wrong bytes consumed");
    assert!(is_complete, "Expected headers complete");
    assert_eq!(headers.0.get("host"), Some(&"example.com".to_string()));
    assert_eq!(headers.0.get("content-length"), Some(&"42".to_string()));
}

#[test]
fn test_partial_headers() {
    let mut headers = Headers::new();
    let input = b"Host: example.com\r\nContent-Length: 42".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_ok(), "Expected Ok, got {:?}", result);
    let (bytes_consumed, is_complete) = result.unwrap();
    assert_eq!(bytes_consumed, 19, "Wrong bytes consumed");
    assert!(!is_complete, "Expected headers incomplete");
    assert_eq!(headers.0.get("host"), Some(&"example.com".to_string()));
}

#[test]
fn test_invalid_utf8() {
    let mut headers = Headers::new();
    let input = vec![0xFF, 0xFE];
    let result = headers.parse(&input);

    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Invalid UTF-8");
}

#[test]
fn test_invalid_header_format() {
    let mut headers = Headers::new();
    let input = b"InvalidHeader\r\n\r\n".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Error parsing name:value");
}

#[test]
fn test_invalid_header_name() {
    let mut headers = Headers::new();
    let input = b"Invalid@Name: value\r\n\r\n".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Invalid header name: invalid@name");
}

#[test]
fn test_header_with_whitespace_key() {
    let mut headers = Headers::new();
    let input = b"Host : value\r\n\r\n".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_err(), "Expected Err, got {:?}", result);
    assert_eq!(result.unwrap_err(), "Key Error - Last char is whitespace");
}

#[test]
fn test_multiple_values_same_header() {
    let mut headers = Headers::new();
    let input = b"Accept: text/html\r\nAccept: application/json\r\n\r\n".to_vec();
    let result = headers.parse(&input);

    assert!(result.is_ok(), "Expected Ok, got {:?}", result);
    let (bytes_consumed, is_complete) = result.unwrap();
    assert_eq!(bytes_consumed, 47, "Wrong bytes consumed");
    assert!(is_complete, "Expected headers complete");
    assert_eq!(
        headers.0.get("accept"),
        Some(&"text/html, application/json".to_string())
    );
}
