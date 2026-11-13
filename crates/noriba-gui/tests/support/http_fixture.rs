//! A tiny HTTP server on `127.0.0.1:0` for the browser tests: a route table
//! (body, status, headers, redirects). Tests never reach the network.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Route {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Route {
    pub fn html(body: &str) -> Route {
        Route {
            status: 200,
            headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())],
            body: body.as_bytes().to_vec(),
        }
    }

    pub fn redirect(to: &str) -> Route {
        Route {
            status: 302,
            headers: vec![("Location".into(), to.into())],
            body: Vec::new(),
        }
    }
}

pub struct HttpFixture {
    pub origin: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    hits: Arc<Mutex<Vec<String>>>,
    /// (path, Cookie header) of every request that carried one.
    cookies: Arc<Mutex<Vec<(String, String)>>>,
}

impl HttpFixture {
    pub fn start() -> HttpFixture {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::default();
        let hits: Arc<Mutex<Vec<String>>> = Arc::default();
        let cookies: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let (r, h, c) = (routes.clone(), hits.clone(), cookies.clone());
        // The thread ends with the process: the listener lives as long as
        // the test binary.
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (r, h, c) = (r.clone(), h.clone(), c.clone());
                std::thread::spawn(move || serve(stream, &r, &h, &c));
            }
        });
        HttpFixture {
            origin,
            routes,
            hits,
            cookies,
        }
    }

    pub fn route(&self, path: &str, route: Route) {
        self.routes.lock().unwrap().insert(path.to_string(), route);
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// The `Cookie` headers sent with requests for `path`, oldest first.
    pub fn cookies_for(&self, path: &str) -> Vec<String> {
        self.cookies
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, c)| c.clone())
            .collect()
    }

    /// The request paths served so far.
    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

fn serve(
    mut stream: TcpStream,
    routes: &Mutex<HashMap<String, Route>>,
    hits: &Mutex<Vec<String>>,
    cookies: &Mutex<Vec<(String, String)>>,
) {
    let mut buf = [0u8; 4096];
    let mut head = Vec::new();
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => head.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&head);
    let path = text
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();
    hits.lock().unwrap().push(path.clone());
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("cookie")
        {
            cookies
                .lock()
                .unwrap()
                .push((path.clone(), v.trim().to_owned()));
        }
    }
    let route = routes.lock().unwrap().get(&path).cloned();
    let route = route.unwrap_or(Route {
        status: 404,
        headers: Vec::new(),
        body: b"not found".to_vec(),
    });
    let mut out = format!(
        "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n",
        route.status,
        route.body.len()
    );
    for (k, v) in &route.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = stream.write_all(out.as_bytes());
    let _ = stream.write_all(&route.body);
}
