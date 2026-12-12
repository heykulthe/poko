//! Server-sent events (the streaming format of the model APIs).

use std::io::BufRead;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Event {
    pub event: String,
    pub data: String,
}

/// Iterate the events of an SSE stream. Lines split across reads, CRLF line
/// ends, comments and multi-line `data:` fields are all handled.
pub struct Sse<R: BufRead> {
    r: R,
    line: String,
}

impl<R: BufRead> Sse<R> {
    pub fn new(r: R) -> Self {
        Sse { r, line: String::new() }
    }
}

impl<R: BufRead> Iterator for Sse<R> {
    type Item = std::io::Result<Event>;
    fn next(&mut self) -> Option<Self::Item> {
        let mut ev = Event::default();
        let mut any = false;
        loop {
            self.line.clear();
            match self.r.read_line(&mut self.line) {
                Ok(0) => return if any { Some(Ok(ev)) } else { None },
                Ok(_) => {}
                Err(e) => return Some(Err(e)),
            }
            let l = self.line.trim_end_matches(['\r', '\n']);
            if l.is_empty() {
                if any {
                    return Some(Ok(ev));
                }
                continue;
            }
            if l.starts_with(':') {
                continue; // comment / keep-alive
            }
            let (k, v) = l.split_once(':').unwrap_or((l, ""));
            let v = v.strip_prefix(' ').unwrap_or(v);
            match k {
                "event" => ev.event = v.to_string(),
                "data" => {
                    if !ev.data.is_empty() {
                        ev.data.push('\n');
                    }
                    ev.data.push_str(v);
                }
                _ => {}
            }
            any = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_events() {
        let raw = "event: message_start\r\ndata: {\"a\":1}\r\n\r\n: ping\n\nevent: content_block_delta\ndata: {\"x\":\ndata: 2}\n\ndata: [DONE]\n";
        let evs: Vec<Event> = Sse::new(std::io::Cursor::new(raw)).map(|e| e.unwrap()).collect();
        assert_eq!(evs.len(), 3);
        assert_eq!(evs[0], Event { event: "message_start".into(), data: "{\"a\":1}".into() });
        assert_eq!(evs[1].data, "{\"x\":\n2}");
        assert_eq!(evs[2], Event { event: String::new(), data: "[DONE]".into() });
    }

    #[test]
    fn tiny_reads() {
        // a reader that hands out one byte at a time
        struct Slow(Vec<u8>, usize);
        impl std::io::Read for Slow {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                if self.1 >= self.0.len() || b.is_empty() {
                    return Ok(0);
                }
                b[0] = self.0[self.1];
                self.1 += 1;
                Ok(1)
            }
        }
        let raw = b"event: a\ndata: hello\n\nevent: b\ndata: world\n\n".to_vec();
        let r = std::io::BufReader::with_capacity(1, Slow(raw, 0));
        let evs: Vec<Event> = Sse::new(r).map(|e| e.unwrap()).collect();
        assert_eq!(evs.iter().map(|e| e.data.as_str()).collect::<Vec<_>>(), ["hello", "world"]);
    }
}
