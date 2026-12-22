#![allow(clippy::unwrap_used, reason = "a failed socket or open is the test failing")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

use crate::engine::remote::{Login, Remote, RemoteStore};
use crate::error::Error;

const EMPTY: &str = r#"{"head":{"vars":[]},"results":{"bindings":[{}]}}"#;

/// A server that answers one request with `status` and `body`, and hands back the request's header lines, names lower-cased.
fn server(status: &'static str, body: &'static str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sparql", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            let (name, value) = line.split_once(':').unwrap_or((&line, ""));
            let name = name.to_lowercase();
            if name == "content-length" {
                length = value.trim().parse().unwrap();
            }
            head.push_str(&name);
            head.push(':');
            head.push_str(value);
        }
        let mut payload = vec![0; length];
        reader.read_exact(&mut payload).unwrap();
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/sparql-results+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        reader.get_mut().write_all(reply.as_bytes()).unwrap();
        head
    });
    (url, handle)
}

fn remote(url: &str, login: Option<Login>) -> Remote {
    Remote {
        query: url.to_owned(),
        store: url.replace("/sparql", "/data"),
        login,
    }
}

#[test]
fn open_sends_the_login_as_basic_auth() {
    let (url, handle) = server("200 OK", EMPTY);
    let login = Login {
        user: "reader".to_owned(),
        password: "s3cret".to_owned(),
    };
    RemoteStore::open(remote(&url, Some(login))).unwrap();
    assert!(
        handle
            .join()
            .unwrap()
            .contains("authorization: Basic cmVhZGVyOnMzY3JldA==\r\n")
    );
}

#[test]
fn open_without_login_sends_no_authorization() {
    let (url, handle) = server("200 OK", EMPTY);
    RemoteStore::open(remote(&url, None)).unwrap();
    assert!(!handle.join().unwrap().contains("authorization:"));
}

#[test]
fn open_refused_by_the_server_is_an_error() {
    let (url, handle) = server("401 Unauthorized", "no");
    let opened = RemoteStore::open(remote(&url, None));
    handle.join().unwrap();
    assert!(matches!(opened, Err(Error::Sparql(message)) if message.starts_with("401")));
}

#[test]
fn open_on_nothing_listening_is_an_http_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sparql", listener.local_addr().unwrap());
    drop(listener);
    assert!(matches!(RemoteStore::open(remote(&url, None)), Err(Error::Http(_))));
}

#[test]
fn version_names_the_endpoint() {
    let (url, handle) = server("200 OK", EMPTY);
    let store = RemoteStore::open(remote(&url, None)).unwrap();
    handle.join().unwrap();
    assert_eq!(crate::store::Triplestore::version(&store), format!("remote {url}"));
}
