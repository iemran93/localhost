use std::collections::HashMap;

#[derive(Debug)]
pub struct Headers(pub HashMap<String, String>);

impl Headers {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    pub fn parse(&mut self, data: &[u8]) -> Result<(usize, bool), String> {
        let s = match std::str::from_utf8(data) {
            Ok(s) => s,
            Err(_) => return Err("Invalid UTF-8".to_string()),
        };
        let mut bc: usize = 0;
        loop {
            if let Some(fl_idx) = s[bc..].find("\r\n") {
                if fl_idx == 0 {
                    // end of headers
                    return Ok((bc + 2, true));
                }
                // get the key,value
                let fl: String = s[bc..fl_idx + bc].into();
                self.parse_field_line(&fl)?;
                bc += fl.len() + 2
            } else {
                // need more data
                break;
            }
        }
        Ok((bc, false))
    }

    pub fn parse_field_line(&mut self, fl: &str) -> Result<(), String> {
        let fl_s: Vec<&str> = fl.trim().splitn(2, ":").collect();
        if fl_s.len() != 2 {
            return Err(format!("Error parsing name:value"));
        }
        let key = fl_s[0];
        if let Some(last_char) = key.chars().last() {
            if last_char.is_whitespace() {
                return Err(format!("Key Error - Last char is whitespace"));
            }
        }
        let value = fl_s[1].trim();
        let key = key.to_string().to_lowercase();
        if !is_valid_header_name(&key) {
            return Err(format!("Invalid header name: {}", key));
        }
        let value = value.to_string().to_lowercase();

        match self.0.get_mut(&key) {
            Some(existing) => existing.push_str(&format!(", {}", value)),
            None => {
                self.0.insert(key, value);
            }
        }
        Ok(())
    }
}

fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
}
