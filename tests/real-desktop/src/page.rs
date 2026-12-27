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

/// A letter that is much longer than the box it is in, and something below that
/// a click must not reach. The page tells what was clicked.
pub const LETTER: &str = "letter";
const LONG_LETTER: &str = r#"<!doctype html><html lang="en"><title>Long letter</title>
<style>body{font:20px sans-serif;margin:40px}#box{height:160px;width:640px;overflow:auto;border:1px solid}
#below{height:1500px}</style>
<h1>Long letter</h1>
<div id="box"><div id="letter" role="textbox" aria-multiline="true" aria-label="Letter" contenteditable="true"></div></div>
<div id="below"><button id="delete">Delete everything</button></div>
<script>
const lines = Array.from({ length: 40 }, (_, line) => `Line ${line + 1} of the letter.`);
document.getElementById("letter").innerText = lines.join("\n");
addEventListener("click", ({ target }) => fetch("/clicked/" + target.closest("[id]").id));
</script></html>"#;

/// A box that the page draws over the real one, as many do, and an offer that
/// lies over a button. The page tells what was ticked and clicked.
pub const MEAL: &str = "meal";
const HIDDEN_THINGS: &str = r#"<!doctype html><html lang="en"><title>Meal</title>
<style>body{font:20px sans-serif;margin:40px}label{position:relative;display:block;padding-left:40px;height:32px}
label input,label span{position:absolute;left:0;top:0;width:28px;height:28px;margin:0;box-sizing:border-box}
label input{opacity:0}label span{border:2px solid}
#drink{position:absolute;left:80px;top:280px;font:inherit}
#offer{position:fixed;left:0;top:200px;width:100%;height:200px;font:inherit}</style>
<h1>Meal</h1><label><input type="checkbox" id="box"><span></span>Vegetarian</label>
<button id="drink">Choose a drink</button><button id="offer">Take our offer</button>
<script>
document.getElementById("box").addEventListener("change", () => fetch("/ticked"));
for (const id of ["drink", "offer"])
  document.getElementById(id).addEventListener("click", () => fetch("/clicked/" + id));
</script></html>"#;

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
                        match path.trim_start_matches('/') {
                            LETTER => LONG_LETTER,
                            MEAL => HIDDEN_THINGS,
                            _ => FORM,
                        }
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

    /// Everything that was asked for, for when something is missing.
    pub fn opened(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|(_, path, _)| path.clone()).collect()
    }

    pub fn was_opened(&self, wanted: &str) -> bool {
        let requests = self.requests.lock().unwrap();
        requests.iter().any(|(_, path, _)| path == wanted)
    }
}
