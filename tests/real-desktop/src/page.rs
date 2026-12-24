//! A web page with a form, on this computer.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

const FORM: &str = r#"<!doctype html><html lang="en"><title>Guest list</title>
<style>body{font:20px sans-serif;margin:40px}input{font:inherit;display:block;margin:0 0 24px;width:400px}</style>
<h1>Guest list</h1><form method="post">
<label>Full name<input name="name"></label>
<label>Message<input name="message"></label>
<label>Guests<input name="guests" type="range" min="0" max="100" value="0"></label>
<button>Send</button></form>
<div style="height:3000px"></div><p>The end of the page</p></html>"#;

#[derive(Clone, Default)]
pub struct Page {
    /// Requests, as method, path and body.
    requests: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl Page {
    /// Returns the page and its address.
    pub fn start() -> (Self, String) {
        let page = Self::default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let requests = page.requests.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let requests = requests.clone();
                thread::spawn(move || {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    let mut length = 0;
                    reader.read_line(&mut line).unwrap_or_default();
                    let mut words = line.split(' ').map(str::to_owned);
                    let method = words.next().unwrap_or_default();
                    let path = words.next().unwrap_or_default();
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap_or_default() <= 2 {
                            break;
                        }
                        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap_or_default();
                        }
                    }
                    let mut body = vec![0; length];
                    if reader.read_exact(&mut body).is_err() {
                        return;
                    }
                    let answer = if method == "POST" {
                        "<title>Thank you</title><h1>Thank you</h1>"
                    } else {
                        FORM
                    };
                    requests.lock().unwrap().push((
                        method,
                        path,
                        String::from_utf8_lossy(&body).into_owned(),
                    ));
                    // The browser may have closed the connection.
                    let _ = write!(
                        reader.get_mut(),
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                        answer.len()
                    );
                });
            }
        });
        (page, address)
    }

    /// What was sent with the form, latest last.
    pub fn sent(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(method, ..)| method == "POST")
            .map(|(.., body)| body.clone())
            .collect()
    }

    pub fn was_opened(&self, wanted: &str) -> bool {
        let requests = self.requests.lock().unwrap();
        requests.iter().any(|(_, path, _)| path == wanted)
    }
}
