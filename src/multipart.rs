//! Minimal multipart/form-data encoder, so an upload is plain bytes that retries can resend.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// Encodes one file part plus text fields. Returns (body, content type).
pub(crate) fn encode(file_name: &str, file: &[u8], fields: &[(&str, &str)]) -> (Vec<u8>, String) {
    let boundary = format!(
        "mailsfit-{:016x}{:016x}",
        RandomState::new().build_hasher().finish(),
        RandomState::new().build_hasher().finish()
    );
    let mut out = Vec::with_capacity(file.len() + 512);
    let push = |out: &mut Vec<u8>, s: &str| out.extend_from_slice(s.as_bytes());
    push(&mut out, &format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
        sanitize(file_name)
    ));
    out.extend_from_slice(file);
    push(&mut out, "\r\n");
    for (name, value) in fields {
        push(
            &mut out,
            &format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"),
        );
    }
    push(&mut out, &format!("--{boundary}--\r\n"));
    (out, format!("multipart/form-data; boundary={boundary}"))
}

/// Keeps a file name from breaking out of its quoted header value.
fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c == '"' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_parts_and_escapes_file_name() {
        let (body, ct) = super::encode("a\"b\r\n.csv", b"email\nx@y.z\n", &[("name", "Leads")]);
        let body = String::from_utf8(body).unwrap();
        let boundary = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
        assert!(body.starts_with(&format!("--{boundary}\r\n")));
        assert!(body.contains("filename=\"a_b__.csv\""));
        assert!(body.contains("\r\n\r\nemail\nx@y.z\n\r\n"));
        assert!(body.contains("name=\"name\"\r\n\r\nLeads\r\n"));
        assert!(body.ends_with(&format!("--{boundary}--\r\n")));
    }
}
