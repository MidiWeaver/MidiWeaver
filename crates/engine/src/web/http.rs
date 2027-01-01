//! Just enough HTTP for the browsers: one request for each connection.

use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The longest request without its body, in bytes.
const HEAD: usize = 8 * 1024;
/// How long a browser may take to send its request.
const PATIENCE: Duration = Duration::from_secs(10);

/// Sent with everything. The page only loads what comes from here, and no other
/// page can show it.
const ALWAYS: &str = "Connection: close\r\n\
    Content-Security-Policy: default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Referrer-Policy: no-referrer\r\n";

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    /// Without what follows a `?`.
    pub path: String,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Why there is no request to answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The browser is gone, or too slow.
    Gone,
    /// The status that it deserves.
    Wrong(u16),
}

impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Self::Gone
    }
}

impl Request {
    /// Reading from `stream` must not wait for ever. `longest` gives the length
    /// that its body may have, in bytes, before it is read.
    pub fn read(
        stream: &mut impl Read,
        longest: impl FnOnce(&Self) -> usize,
    ) -> Result<Self, Failure> {
        let start = Instant::now();
        let mut bytes = Vec::new();
        let mut more = |bytes: &mut Vec<u8>| {
            let mut buffer = [0; 4096];
            let count = stream.read(&mut buffer)?;
            if count == 0 || start.elapsed() > PATIENCE {
                return Err(Failure::Gone);
            }
            bytes.extend(&buffer[..count]);
            Ok(())
        };
        let (mut request, length) = loop {
            if let Some(found) = Self::parse(&bytes)? {
                break found;
            }
            if bytes.len() > HEAD {
                return Err(Failure::Wrong(431));
            }
            more(&mut bytes)?;
        };
        let wanted = match request.header("content-length") {
            Some(text) => text.parse().map_err(|_| Failure::Wrong(400))?,
            None if request.header("transfer-encoding").is_some() => {
                return Err(Failure::Wrong(411));
            }
            None => 0,
        };
        if wanted > longest(&request) {
            return Err(Failure::Wrong(413));
        }
        while bytes.len() < length + wanted {
            more(&mut bytes)?;
        }
        request.body = bytes[length..length + wanted].to_vec();
        Ok(request)
    }

    /// With the length of what has been read. `None` if it is not complete.
    fn parse(bytes: &[u8]) -> Result<Option<(Self, usize)>, Failure> {
        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut parsed = httparse::Request::new(&mut headers);
        let status = parsed.parse(bytes).map_err(|_| Failure::Wrong(400))?;
        let httparse::Status::Complete(length) = status else {
            return Ok(None);
        };
        let path = parsed.path.unwrap_or_default();
        let headers = parsed.headers.iter().map(|header| {
            let value = String::from_utf8_lossy(header.value);
            (header.name.to_ascii_lowercase(), value.trim().to_owned())
        });
        let request = Self {
            method: parsed.method.unwrap_or_default().into(),
            path: path.split('?').next().unwrap_or_default().into(),
            headers: headers.collect(),
            body: Vec::new(),
        };
        Ok(Some((request, length)))
    }

    /// `name` is in lowercase.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let (_, value) = headers.find(|(other, _)| other == name)?;
        Some(value)
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        let cookies = self.header("cookie")?.split(';');
        let mut cookies = cookies.filter_map(|cookie| cookie.trim().split_once('='));
        cookies
            .find(|(other, _)| *other == name)
            .map(|(_, value)| value)
    }

    /// Whether it comes from our own page. Another site that somebody visits can
    /// send requests here too, but the browser tells where they come from.
    pub fn is_from_here(&self) -> bool {
        let from = self.header("origin").and_then(|origin| {
            let rest = origin.strip_prefix("http://");
            rest.or_else(|| origin.strip_prefix("https://"))
        });
        let host = self.header("host").filter(|host| !host.is_empty());
        host.is_some_and(|host| from.is_some_and(|from| from.eq_ignore_ascii_case(host)))
    }
}

/// A connection that goes on when the system interrupts it, for example because
/// it froze this program for a while. With a time limit, it does not do so by
/// itself.
pub struct Steady(pub TcpStream);

fn again<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    loop {
        match attempt() {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

impl Read for Steady {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        again(|| self.0.read(buffer))
    }
}

impl Write for Steady {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        again(|| self.0.write(bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// `headers` are complete lines.
pub fn respond(stream: &mut impl Write, status: u16, headers: &str, body: &[u8]) -> io::Result<()> {
    let reason = match status {
        101 => "Switching Protocols",
        200 => "OK",
        204 => "No Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    };
    let (length, always) = match status {
        // They have no body.
        101 => (String::new(), ""),
        204 | 304 => (String::new(), ALWAYS),
        _ => (format!("Content-Length: {}\r\n", body.len()), ALWAYS),
    };
    let head = format!("HTTP/1.1 {status} {reason}\r\n{always}{length}{headers}\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// Gives a few bytes at a time.
    struct Slow<'a>(&'a [u8]);

    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.0.len().min(7).min(buffer.len());
            buffer[..count].copy_from_slice(&self.0[..count]);
            self.0 = &self.0[count..];
            Ok(count)
        }
    }

    fn read(text: &str) -> Result<Request, Failure> {
        Request::read(&mut Slow(text.as_bytes()), |_| 256)
    }

    #[test]
    fn a_request_is_read_with_its_body() {
        let request = read(
            "POST /api/session?x=1 HTTP/1.1\r\nHost: pi.local:8080\r\n\
             Cookie: a=b; midiweaver=key; c\r\nContent-Length: 4\r\n\r\ncodemore",
        );
        let request = request.unwrap();
        assert_eq!((&*request.method, &*request.path), ("POST", "/api/session"));
        assert_eq!(request.body, b"code");
        assert_eq!(request.cookie("midiweaver"), Some("key"));
        assert_eq!(request.cookie("c"), None);
    }

    #[test]
    fn wrong_requests_are_refused() {
        let long = "x".repeat(HEAD);
        for (text, expected) in [
            ("", Failure::Gone),
            ("GET / HTTP/1.1\r\nHost: a\r\n", Failure::Gone),
            (
                "GET / HTTP/1.1\r\nContent-Length: 4\r\n\r\nab",
                Failure::Gone,
            ),
            ("hello\r\n\r\n", Failure::Wrong(400)),
            (
                "POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
                Failure::Wrong(400),
            ),
            (
                "POST / HTTP/1.1\r\nContent-Length: 257\r\n\r\n",
                Failure::Wrong(413),
            ),
            (
                "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
                Failure::Wrong(411),
            ),
            (
                &format!("GET / HTTP/1.1\r\nA: {long}\r\n\r\n"),
                Failure::Wrong(431),
            ),
        ] {
            assert_eq!(read(text).unwrap_err(), expected, "{text:.60}");
        }
    }

    #[test]
    fn only_our_page_may_ask() {
        for (origin, expected) in [
            ("Origin: http://pi.local:8080\r\n", true),
            ("Origin: http://PI.local:8080\r\n", true),
            ("Origin: http://pi.local\r\n", false),
            ("Origin: http://example.com\r\n", false),
            ("Origin: null\r\n", false),
            ("", false),
        ] {
            let text = format!("GET / HTTP/1.1\r\nHost: pi.local:8080\r\n{origin}\r\n");
            assert_eq!(read(&text).unwrap().is_from_here(), expected, "{origin}");
        }
        let text = "GET / HTTP/1.1\r\nHost:\r\nOrigin: http://\r\n\r\n";
        assert!(!read(text).unwrap().is_from_here());
    }

    /// What makes requests, in any order.
    fn piece() -> impl Strategy<Value = Vec<u8>> {
        let known = [
            "GET ",
            "POST ",
            "/api/check",
            "/",
            "?",
            "%",
            " HTTP/1.1",
            "\r\n",
            "\r\n\r\n",
            "\n",
            "Host: a",
            "Origin: http://a",
            "Origin: http://",
            "Cookie: midiweaver=",
            "Cookie: =;;=",
            "Content-Length: ",
            "Transfer-Encoding: chunked",
            "4",
            "-1",
            "99999999999999999999",
            ":",
        ];
        prop_oneof![
            9 => select(known.to_vec()).prop_map(|text| text.as_bytes().to_vec()),
            1 => prop::collection::vec(any::<u8>(), 0..9),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]

        #[test]
        fn noise_is_harmless(pieces in prop::collection::vec(piece(), 0..30), is_request: bool) {
            let mut bytes = pieces.concat();
            if is_request {
                bytes.splice(0..0, *b"GET / HTTP/1.1\r\n");
            }
            if let Ok(request) = Request::read(&mut Slow(&bytes), |_| 256) {
                prop_assert!(request.body.len() <= 256);
                request.cookie("midiweaver");
                request.is_from_here();
            }
        }
    }
}
