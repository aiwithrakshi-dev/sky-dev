//! Splits a stream of server-sent events into the data of each event.

#[derive(Default)]
pub struct EventSplitter {
    /// The start of a line whose end has not arrived.
    line: Vec<u8>,
    data: String,
}

impl EventSplitter {
    /// Returns the data of every event that `bytes` completes. Characters and
    /// lines may be split between calls.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut events = Vec::new();
        for byte in bytes {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = String::from_utf8_lossy(&line);
            let line = line.strip_suffix('\r').unwrap_or(&line);
            if line.is_empty() {
                if !self.data.is_empty() {
                    events.push(std::mem::take(&mut self.data));
                }
            } else if let Some(data) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
            }
            // Comments and event names are not needed: the data says its type.
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_survive_being_cut_anywhere() {
        let stream = ": keep-alive\r\n\r\nevent: a\r\ndata: {\"é\":1}\r\n\r\ndata:one\ndata: two\n\n\ndata: [DONE]\n\n";
        let expected = ["{\"é\":1}", "one\ntwo", "[DONE]"];
        for cut in 0..=stream.len() {
            let mut splitter = EventSplitter::default();
            let (start, end) = stream.as_bytes().split_at(cut);
            let mut events = splitter.push(start);
            events.extend(splitter.push(end));
            assert_eq!(events, expected, "cut at {cut}");
        }
    }

    #[test]
    fn an_unfinished_event_is_not_reported() {
        assert!(EventSplitter::default().push(b"data: half").is_empty());
    }
}
