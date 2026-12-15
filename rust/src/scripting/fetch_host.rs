//! The C# sends with .NET's `HttpClient`. Rust's standard library has no HTTP client, so the sending
//! is a [`FetchTransport`] the host can set ([`FetchHost::set_transport`]); the one in place until then
//! speaks plain HTTP/1.1 over a socket, and answers an `https` request with an error saying a
//! transport is needed. Everything the C# decides — the approved domains, the redirects followed here
//! and checked one by one, a 303 going on as a GET, the timeout, what the script reads back — is
//! decided here the same way, whatever sends.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use super::asl_domains::{ASLDomains, Uri};
use super::asl_runtime::ASLRuntime;
use crate::runtime::host_functions::HostFunctions;
use crate::runtime::script_context::ScriptContext;
use crate::runtime::script_object::ScriptString;
use crate::runtime::value::Value;

/// One request as it goes out: what the script described, after the approvals.
#[derive(Clone, Debug)]
pub struct FetchRequest {
    /// `GET`, `POST`...
    pub method: String,

    /// Where.
    pub address: Uri,

    /// Its headers, in the order given (a body's own among them).
    pub headers: Vec<(String, String)>,

    /// Its body, as UTF-8 text.
    pub body: Option<String>,
}

/// One answer, as a transport hands it back (redirects not followed: [`FetchHost`] follows them).
#[derive(Clone, Debug, Default)]
pub struct FetchResponse {
    /// The status code.
    pub status: i32,

    /// The reason phrase.
    pub status_text: String,

    /// Its headers, in the order they came (a name may come more than once).
    pub headers: Vec<(String, String)>,

    /// Its body, as text.
    pub body: String,
}

/// What sends a request and reads its answer: the Rust stand-in for `HttpClient` (no automatic redirects).
pub trait FetchTransport: Send + Sync {
    /// Sends one request and reads all of its answer within `timeout`; what went wrong, else.
    fn send(&self, request: &FetchRequest, timeout: Duration) -> Result<FetchResponse, String>;
}

/// The engine's half of `fetch` (`System.FetchNative` in the library).
///
/// A request is sent here, by the engine, and the script is not part of it: `start` hands back an
/// id at once, the request runs on a thread of its own, and the answer waits here until the script's event
/// loop asks for it (`EventLoop.watch`) and settles the fetch's promise. A script never runs
/// anywhere but its own thread and never waits.
///
/// Only to approved domains ([`ASLDomains`]): the address asked for, and every address a
/// redirect leads to, which is why redirects are followed here rather than by the transport.
pub struct FetchHost;

const MOST_REDIRECTS: i32 = 20;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(100);

static REQUESTS: OnceLock<Mutex<HashMap<i64, Arc<Request>>>> = OnceLock::new();

static CLIENT: OnceLock<RwLock<Arc<dyn FetchTransport>>> = OnceLock::new();

static NEXT: AtomicI64 = AtomicI64::new(0);

impl FetchHost {
    /// Says what sends every script's requests from now on (an HTTPS-capable client, a test's fake).
    pub fn set_transport(transport: Arc<dyn FetchTransport>) {
        *FetchHost::client().write().unwrap_or_else(|e| e.into_inner()) = transport;
    }

    /// Binds the library's `FetchNative` for one script: `domains` its own list, or null for
    /// [`ASLRuntime::approved_domains`].
    pub(crate) fn bind(host: &HostFunctions, domains: Option<Arc<ASLDomains>>) {
        // Why the last start was refused: the script asks straight after
        let refusal = Rc::new(RefCell::new(String::new()));

        let refused = refusal.clone();
        host.bind(
            "System.FetchNative.start",
            Rc::new(move |_context: &dyn ScriptContext, a: &[Value]| {
                let approved = domains.clone().unwrap_or_else(ASLRuntime::approved_domains);
                let url = FetchHost::text(a, 1).unwrap_or_default();
                let Some(address) = Uri::parse(&url) else {
                    *refused.borrow_mut() = format!("'{}' is not an address", url);
                    return Ok(Value::int(-1));
                };

                if !approved.allows(&address) {
                    *refused.borrow_mut() = FetchHost::refusal(&address);
                    return Ok(Value::int(-1));
                }

                Ok(Value::int(FetchHost::start(
                    approved,
                    FetchHost::text(a, 0).unwrap_or_else(|| "GET".to_string()),
                    address,
                    url,
                    FetchHost::text(a, 2).unwrap_or_default(),
                    FetchHost::text(a, 3),
                    HostFunctions::argument(a, 4).bits() != 0,
                    HostFunctions::argument(a, 5).bits(),
                )))
            }),
        );
        host.bind("System.FetchNative.refusal", Rc::new(move |_, _| Ok(<dyn ScriptContext>::text(&refusal.borrow()))));
        host.bind("System.FetchNative.state", Rc::new(|_, a| Ok(Value::int(FetchHost::find(a).map(|r| r.state()).unwrap_or(2) as i64))));
        host.bind("System.FetchNative.status", Rc::new(|_, a| Ok(Value::int(FetchHost::find(a).map(|r| r.data().status).unwrap_or(0) as i64))));
        host.bind(
            "System.FetchNative.statusText",
            Rc::new(|_, a| Ok(<dyn ScriptContext>::text(&FetchHost::find(a).map(|r| r.data().status_text.clone()).unwrap_or_default()))),
        );
        host.bind("System.FetchNative.url", Rc::new(|_, a| Ok(<dyn ScriptContext>::text(&FetchHost::find(a).map(|r| r.data().url.clone()).unwrap_or_default()))));
        host.bind(
            "System.FetchNative.headers",
            Rc::new(|_, a| Ok(<dyn ScriptContext>::text(&FetchHost::find(a).map(|r| r.data().headers.clone()).unwrap_or_default()))),
        );
        host.bind("System.FetchNative.body", Rc::new(|_, a| Ok(<dyn ScriptContext>::text(&FetchHost::find(a).map(|r| r.data().body.clone()).unwrap_or_default()))));
        host.bind(
            "System.FetchNative.error",
            Rc::new(|_, a| {
                let error = FetchHost::find(a).map(|r| r.data().error.clone()).unwrap_or_else(|| "no such request".to_string());
                Ok(<dyn ScriptContext>::text(&error))
            }),
        );
        host.bind(
            "System.FetchNative.release",
            Rc::new(|_, a| {
                FetchHost::requests().lock().unwrap_or_else(|e| e.into_inner()).remove(&HostFunctions::argument(a, 0).bits());
                Ok(Value::default())
            }),
        );
    }

    fn requests() -> &'static Mutex<HashMap<i64, Arc<Request>>> {
        REQUESTS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn client() -> &'static RwLock<Arc<dyn FetchTransport>> {
        CLIENT.get_or_init(|| RwLock::new(Arc::new(PlainHttp)))
    }

    fn refusal(address: &Uri) -> String {
        if address.scheme() != "http" && address.scheme() != "https" {
            format!("'{}:' is not fetched: only http and https", address.scheme())
        } else {
            format!("'{}' is not an approved domain (ASLRuntime.ApprovedDomains or ASLOptions.ApprovedDomains)", address.host())
        }
    }

    fn text(arguments: &[Value], index: i32) -> Option<String> {
        HostFunctions::argument(arguments, index).object().and_then(|o| o.downcast::<ScriptString>().map(|t| t.text().to_string()))
    }

    fn find(arguments: &[Value]) -> Option<Arc<Request>> {
        FetchHost::requests().lock().unwrap_or_else(|e| e.into_inner()).get(&HostFunctions::argument(arguments, 0).bits()).cloned()
    }

    #[allow(clippy::too_many_arguments)]
    fn start(approved: Arc<ASLDomains>, method: String, address: Uri, url: String, headers: String, body: Option<String>, follow: bool, milliseconds: i64) -> i64 {
        let id = NEXT.fetch_add(1, Ordering::SeqCst) + 1;
        let request = Arc::new(Request::new());
        FetchHost::requests().lock().unwrap_or_else(|e| e.into_inner()).insert(id, request.clone());
        let timeout = if milliseconds > 0 { Duration::from_millis(milliseconds as u64) } else { DEFAULT_TIMEOUT };
        std::thread::spawn(move || FetchHost::send(&request, &approved, method, address, url, headers, body, follow, timeout));
        id
    }

    #[allow(clippy::too_many_arguments)]
    fn send(request: &Request, approved: &ASLDomains, mut method: String, address: Uri, url: String, headers: String, mut body: Option<String>, follow: bool, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let client = FetchHost::client().read().unwrap_or_else(|e| e.into_inner()).clone();
        let mut at = address.clone();
        let mut hop = 0;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                FetchHost::fail(request, &format!("no answer within {} s", FetchHost::seconds(timeout)));
                return;
            }

            let message = FetchHost::message(&method, &at, &headers, body.as_deref());
            let response = match client.send(&message, left) {
                Ok(response) => response,
                Err(_) if Instant::now() >= deadline => {
                    FetchHost::fail(request, &format!("no answer within {} s", FetchHost::seconds(timeout)));
                    return;
                }
                Err(failure) => {
                    FetchHost::fail(request, &failure);
                    return;
                }
            };

            // A redirect is a new request: to an approved domain, or not at all
            let location = response.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("Location")).map(|(_, value)| value.clone());
            if let (true, true, Some(location)) = (follow, FetchHost::is_redirect(response.status), location) {
                if hop >= MOST_REDIRECTS {
                    FetchHost::fail(request, &format!("more than {} redirects", MOST_REDIRECTS));
                    return;
                }

                let Some(next) = at.join(&location) else {
                    FetchHost::fail(request, &format!("'{}' is not an address", location));
                    return;
                };

                if !approved.allows(&next) {
                    FetchHost::fail(request, &format!("redirected to {}", FetchHost::refusal(&next)));
                    return;
                }

                // 303, and 301/302 after a POST, go on as a GET with no body, as browsers do
                if response.status == 303 || ((response.status == 301 || response.status == 302) && method == "POST") {
                    method = if method == "HEAD" { "HEAD".to_string() } else { "GET".to_string() };
                    body = None;
                }

                at = next;
                hop += 1;
                continue;
            }

            let mut data = request.data();
            data.status = response.status;
            data.status_text = response.status_text;
            data.url = if at == address { url } else { at.to_string() };

            // One line a header, its values joined, as HttpClient gives them
            let mut names: Vec<String> = Vec::new();
            let mut values: HashMap<String, Vec<String>> = HashMap::new();
            for (name, value) in response.headers {
                let key = name.to_lowercase();
                if !values.contains_key(&key) {
                    names.push(name);
                }

                values.entry(key).or_default().push(value);
            }

            let mut lines = String::new();
            for name in names {
                lines.push_str(&name);
                lines.push_str(": ");
                lines.push_str(&values[&name.to_lowercase()].join(", "));
                lines.push('\n');
            }

            data.headers = lines;
            data.body = response.body;
            drop(data);
            request.state.store(1, Ordering::Release);
            return;
        }
    }

    fn is_redirect(status: i32) -> bool {
        matches!(status, 301 | 302 | 303 | 307 | 308)
    }

    fn fail(request: &Request, error: &str) {
        request.data().error = error.to_string();
        request.state.store(2, Ordering::Release);
    }

    // `{0:0.###}`: seconds, up to three places
    fn seconds(timeout: Duration) -> String {
        let text = format!("{:.3}", timeout.as_secs_f64());
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }

    // The request as the script described it: `Name: value` lines, a body as UTF-8 text
    fn message(method: &str, address: &Uri, headers: &str, body: Option<&str>) -> FetchRequest {
        let mut made = FetchRequest { method: method.to_string(), address: address.clone(), headers: Vec::new(), body: body.map(str::to_string) };
        let mut typed = false;
        for line in headers.split('\n') {
            let Some(colon) = line.find(':') else { continue };
            if colon == 0 {
                continue;
            }

            let name = line[..colon].trim().to_string();
            let value = line[colon + 1..].trim().to_string();
            // A header about the body goes with the body, only when there is one
            let about_body = FetchHost::is_content_header(&name);
            if about_body && made.body.is_none() {
                continue;
            }

            typed |= name.eq_ignore_ascii_case("Content-Type");
            made.headers.push((name, value));
        }

        if made.body.is_some() && !typed {
            made.headers.push(("Content-Type".to_string(), "text/plain;charset=UTF-8".to_string()));
        }

        made
    }

    fn is_content_header(name: &str) -> bool {
        let name = name.to_ascii_lowercase();
        name.starts_with("content-") || name == "expires" || name == "last-modified" || name == "allow"
    }
}

// What one request has come to: 0 going, 1 answered, 2 failed — written last, so what it says is there when it says so
struct Request {
    state: AtomicI32,
    data: Mutex<RequestData>,
}

#[derive(Default)]
struct RequestData {
    status: i32,
    status_text: String,
    url: String,
    headers: String,
    body: String,
    error: String,
}

impl Request {
    fn new() -> Request {
        Request { state: AtomicI32::new(0), data: Mutex::new(RequestData::default()) }
    }

    fn state(&self) -> i32 {
        self.state.load(Ordering::Acquire)
    }

    fn data(&self) -> std::sync::MutexGuard<'_, RequestData> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// HTTP/1.1 over a socket, one connection a request: what sends until a host sets a transport of its own
struct PlainHttp;

impl FetchTransport for PlainHttp {
    fn send(&self, request: &FetchRequest, timeout: Duration) -> Result<FetchResponse, String> {
        let address = &request.address;
        if address.scheme() != "http" {
            return Err(format!(
                "'{}' needs a transport that speaks {} (FetchHost::set_transport): only plain http is built in",
                address, address.scheme()
            ));
        }

        let host = address.host().trim_start_matches('[').trim_end_matches(']');
        let port = address.port().unwrap_or(80);
        let target = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or_else(|| format!("'{}' has no address", host))?;
        let mut stream = TcpStream::connect_timeout(&target, timeout).map_err(|e| e.to_string())?;
        stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;

        let mut head = format!("{} {} HTTP/1.1\r\nHost: {}", request.method, address.path_and_query(), address.host());
        if let Some(port) = address.port() {
            head.push_str(&format!(":{}", port));
        }

        head.push_str("\r\nConnection: close\r\n");
        for (name, value) in &request.headers {
            if !name.eq_ignore_ascii_case("Host") && !name.eq_ignore_ascii_case("Connection") && !name.eq_ignore_ascii_case("Content-Length") {
                head.push_str(&format!("{}: {}\r\n", name, value));
            }
        }

        if let Some(body) = &request.body {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }

        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
        if let Some(body) = &request.body {
            stream.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        }

        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).map_err(|e| e.to_string())?;
        PlainHttp::read(&answer, request.method == "HEAD")
    }
}

impl PlainHttp {
    fn read(answer: &[u8], head_only: bool) -> Result<FetchResponse, String> {
        let end = answer.windows(4).position(|w| w == b"\r\n\r\n").ok_or("the answer has no end to its head")?;
        let head = String::from_utf8_lossy(&answer[..end]);
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap_or_default();
        let mut parts = status_line.splitn(3, ' ');
        let _version = parts.next();
        let status: i32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("'{}' is not a status line", status_line))?;
        let status_text = parts.next().unwrap_or_default().to_string();

        let mut headers = Vec::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_string(), value.trim().to_string()));
            }
        }

        let header = |wanted: &str| headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, v)| v.clone());
        let rest = &answer[end + 4..];
        let body: Vec<u8> = if head_only || status == 204 || status == 304 {
            Vec::new()
        } else if header("Transfer-Encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked")) {
            PlainHttp::unchunked(rest)?
        } else if let Some(length) = header("Content-Length").and_then(|v| v.parse::<usize>().ok()) {
            rest[..length.min(rest.len())].to_vec()
        } else {
            rest.to_vec()
        };

        Ok(FetchResponse { status, status_text, headers, body: String::from_utf8_lossy(&body).into_owned() })
    }

    fn unchunked(mut rest: &[u8]) -> Result<Vec<u8>, String> {
        let mut body = Vec::new();
        loop {
            let line_end = rest.windows(2).position(|w| w == b"\r\n").ok_or("a chunk has no size")?;
            let size_text = String::from_utf8_lossy(&rest[..line_end]);
            let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).map_err(|e| e.to_string())?;
            rest = &rest[line_end + 2..];
            if size == 0 {
                return Ok(body);
            }

            if rest.len() < size {
                return Err("a chunk ends early".to_string());
            }

            body.extend_from_slice(&rest[..size]);
            rest = rest.get(size + 2..).unwrap_or(&[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_described_as_the_script_said() {
        let at = Uri::parse("http://a.com/x").unwrap();
        let made = FetchHost::message("POST", &at, "Accept: text/html\nContent-Type: application/json\nbad line\n", Some("{}"));
        assert_eq!(made.headers, vec![("Accept".into(), "text/html".into()), ("Content-Type".into(), "application/json".into())]);
        let plain = FetchHost::message("POST", &at, "", Some("hi"));
        assert_eq!(plain.headers, vec![("Content-Type".into(), "text/plain;charset=UTF-8".into())]);
        assert_eq!(FetchHost::seconds(Duration::from_millis(1500)), "1.5");
        assert_eq!(FetchHost::seconds(Duration::from_secs(100)), "100");
    }

    #[test]
    fn answers_are_read() {
        let answer = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX-A: 1\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
        let read = PlainHttp::read(answer, false).unwrap();
        assert_eq!((read.status, read.status_text.as_str(), read.body.as_str()), (200, "OK", "abcde"));
    }
}
