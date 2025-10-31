pub fn parse_chunked_body(data: &[u8]) -> Result<(usize, Vec<u8>, bool), String> {
    // (byte_consumed, slice of body), Error
    let mut bc = 0;
    let mut body: Vec<u8> = vec![];
    let mut done: bool = false;

    let s = match std::str::from_utf8(data) {
        Ok(s) => s,
        Err(_) => return Err("Invalid UTF-8".to_string()),
    };

    while bc < s.len() {
        if let Some(end) = s[bc..].find("\r\n") {
            let size_str = &s[bc..bc + end];
            let size =
                usize::from_str_radix(size_str.trim(), 16).map_err(|_| "Invalid chunk size")?;

            bc += end + 2;
            if size == 0 {
                // final chunk
                if s[bc..].starts_with("\r\n") {
                    bc += 2;
                    done = true;
                };
                break;
            }

            if bc + size + 2 > s.len() {
                break; // need more data
            }

            body.extend_from_slice(&data[bc..bc + size]);
            bc += size + 2;
        } else {
            break;
        }
    }
    Ok((bc, body, done))
}
