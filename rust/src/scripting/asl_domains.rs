//! Also holds [`Uri`], what stands for `System.Uri` here: an absolute http-style address, as much of
//! one as approving it and following its redirects needs.

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, Mutex};

/// The domains a script's `fetch` may reach.
///
/// The network is on for every script, and a request goes out only to a host on its list: anything
/// else, and every redirect that leads anywhere else, is refused and the fetch rejects saying which
/// host it was. The list is the host program's to write — ASL keeps none of its own.
///
/// An entry is a host name: `api.example.com` is that host only, `*.example.com` any host
/// under it (not `example.com` itself: list both for both), `*` any host at all. Case does
/// not matter; a scheme, a port or a path written in one is ignored. Only `http` and `https`
/// are ever fetched.
///
/// Shared between a script and the requests it has going (`Arc`), so it is read under a lock (the
/// C# `_guard`, which a Rust `Mutex` is).
pub struct ASLDomains {
    entries: Mutex<Arc<Vec<String>>>,
}

impl ASLDomains {
    /// A list that lets nothing through.
    pub fn none() -> ASLDomains {
        ASLDomains::new(&[])
    }

    /// A list that lets every host through: for a tool on a developer's machine, not a game.
    pub fn any() -> ASLDomains {
        ASLDomains::new(&["*"])
    }

    /// What it holds.
    pub fn entries(&self) -> Arc<Vec<String>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// A list holding these: host names, `*.` patterns, or `*`.
    pub fn new(entries: &[&str]) -> ASLDomains {
        ASLDomains { entries: Mutex::new(Arc::new(ASLDomains::clean(entries.iter().copied()))) }
    }

    /// Adds entries. This list, to add more.
    pub fn approve(&self, entries: &[&str]) -> &ASLDomains {
        let mut current = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut made: Vec<String> = Vec::new();
        for entry in current.iter().cloned().chain(ASLDomains::clean(entries.iter().copied())) {
            if !made.contains(&entry) {
                made.push(entry);
            }
        }

        *current = Arc::new(made);
        self
    }

    /// Takes entries off. This list.
    pub fn revoke(&self, entries: &[&str]) -> &ASLDomains {
        let gone: HashSet<String> = ASLDomains::clean(entries.iter().copied()).into_iter().collect();
        let mut current = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        *current = Arc::new(current.iter().filter(|e| !gone.contains(*e)).cloned().collect());
        self
    }

    /// Takes every entry off.
    pub fn clear(&self) {
        *self.entries.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(Vec::new());
    }

    /// Whether a script may fetch this address: http or https, its host on the list.
    pub fn allows(&self, address: &Uri) -> bool {
        (address.scheme() == "http" || address.scheme() == "https") && self.allows_host(address.host())
    }

    /// Whether a host name is on the list.
    pub fn allows_host(&self, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_lowercase();
        for entry in self.entries().iter() {
            if entry == "*" || *entry == host || (entry.starts_with("*.") && host.ends_with(&entry[1..])) {
                return true;
            }
        }

        false
    }

    // `https://Api.Example.com:443/x` is `api.example.com`: an entry names a host and nothing more
    fn clean<'a>(entries: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut cleaned = Vec::new();
        for written in entries {
            let mut entry = written.trim().to_lowercase();
            if let Some(scheme) = entry.find("://") {
                entry = entry[scheme + 3..].to_string();
            }

            if let Some(end) = entry.find(['/', ':', '?', '#']) {
                entry.truncate(end);
            }

            let entry = entry.trim_end_matches('.');
            if !entry.is_empty() {
                cleaned.push(entry.to_string());
            }
        }

        cleaned
    }
}

/// An absolute address: what stands for `System.Uri` (as `Uri.TryCreate(text, UriKind.Absolute)` reads one).
///
/// Its scheme and host lowercased; a port when one was written; the path and query as written (a
/// fragment is dropped: it never goes to a server). A host is not converted to its IDN (punycode) form.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Uri {
    scheme: String,
    host: String,
    port: Option<u16>,
    path_and_query: String,
    hierarchical: bool,
}

impl Uri {
    /// Its scheme, lowercase (`https`).
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// Its host, lowercase; empty when it has none (`mailto:`).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Its port, when one was written.
    pub fn port(&self) -> Option<u16> {
        self.port
    }

    /// Its path and query (`/a/b?c=d`).
    pub fn path_and_query(&self) -> &str {
        &self.path_and_query
    }

    /// Reads an absolute address, or null when the text is none.
    pub fn parse(text: &str) -> Option<Uri> {
        let text = text.trim();
        let colon = text.find(':')?;
        let scheme = &text[..colon];
        let mut letters = scheme.chars();
        if !letters.next()?.is_ascii_alphabetic() || !letters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
            return None;
        }

        let rest = text[colon + 1..].split('#').next().unwrap_or("");
        let Some(after) = rest.strip_prefix("//") else {
            // Not hierarchical (`mailto:a@b`): a scheme and what follows it
            return Some(Uri { scheme: scheme.to_lowercase(), host: String::new(), port: None, path_and_query: rest.to_string(), hierarchical: false });
        };

        let end = after.find(['/', '?']).unwrap_or(after.len());
        let authority = &after[..end];
        let mut path = after[end..].to_string();
        if path.is_empty() || path.starts_with('?') {
            path.insert(0, '/');
        }

        let authority = authority.rsplit_once('@').map(|(_, host)| host).unwrap_or(authority);
        let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
            let close = bracketed.find(']')?;
            let port = bracketed[close + 1..].strip_prefix(':');
            (format!("[{}]", &bracketed[..close]), port)
        } else {
            match authority.rsplit_once(':') {
                Some((host, port)) => (host.to_string(), Some(port)),
                None => (authority.to_string(), None),
            }
        };

        let port = match port {
            Some("") | None => None,
            Some(port) => Some(port.parse::<u16>().ok()?),
        };

        if host.is_empty() || host.contains(|c: char| c.is_whitespace()) {
            return None;
        }

        Some(Uri { scheme: scheme.to_lowercase(), host: host.to_lowercase(), port, path_and_query: path, hierarchical: true })
    }

    /// Another address read against this one, as a redirect's `Location` is (`new Uri(base, relative)`).
    pub fn join(&self, reference: &str) -> Option<Uri> {
        let reference = reference.trim();
        if let Some(absolute) = Uri::parse(reference) {
            return Some(absolute);
        }

        if !self.hierarchical {
            return None;
        }

        let reference = reference.split('#').next().unwrap_or("");
        if reference.starts_with("//") {
            return Uri::parse(&format!("{}:{}", self.scheme, reference));
        }

        let mut joined = self.clone();
        if reference.is_empty() {
            return Some(joined);
        }

        if reference.starts_with('?') {
            let path = self.path_and_query.split('?').next().unwrap_or("/");
            joined.path_and_query = format!("{}{}", path, reference);
            return Some(joined);
        }

        let (path, query) = match reference.split_once('?') {
            Some((path, query)) => (path.to_string(), format!("?{}", query)),
            None => (reference.to_string(), String::new()),
        };

        let merged = if path.starts_with('/') {
            path
        } else {
            let current = self.path_and_query.split('?').next().unwrap_or("/");
            let directory = &current[..current.rfind('/').map(|i| i + 1).unwrap_or(0)];
            format!("{}{}", directory, path)
        };

        joined.path_and_query = format!("{}{}", Uri::without_dots(&merged), query);
        Some(joined)
    }

    // RFC 3986's remove_dot_segments
    fn without_dots(path: &str) -> String {
        let mut out: Vec<&str> = Vec::new();
        let segments: Vec<&str> = path.split('/').collect();
        for (i, segment) in segments.iter().enumerate() {
            match *segment {
                "." => {
                    if i == segments.len() - 1 {
                        out.push("");
                    }
                }
                ".." => {
                    if out.len() > 1 {
                        out.pop();
                    }

                    if i == segments.len() - 1 {
                        out.push("");
                    }
                }
                other => out.push(other),
            }
        }

        let joined = out.join("/");
        if joined.starts_with('/') {
            joined
        } else {
            format!("/{}", joined)
        }
    }
}

impl fmt::Display for Uri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.hierarchical {
            return write!(f, "{}:{}", self.scheme, self.path_and_query);
        }

        write!(f, "{}://{}", self.scheme, self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{}", port)?;
        }

        f.write_str(&self.path_and_query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_name_hosts() {
        let domains = ASLDomains::new(&["https://Api.Example.com:443/x", "*.cdn.net"]);
        assert_eq!(*domains.entries(), vec!["api.example.com".to_string(), "*.cdn.net".to_string()]);
        assert!(domains.allows(&Uri::parse("https://api.example.com/v1").unwrap()));
        assert!(domains.allows(&Uri::parse("http://a.cdn.net").unwrap()));
        assert!(!domains.allows(&Uri::parse("http://cdn.net").unwrap()));
        assert!(!domains.allows(&Uri::parse("ftp://api.example.com").unwrap()));
        domains.revoke(&["api.example.com"]);
        assert!(!domains.allows_host("api.example.com"));
        assert!(ASLDomains::any().allows_host("anything.at.all"));
    }

    #[test]
    fn addresses_join_as_redirects_do() {
        let at = Uri::parse("https://a.com/x/y?q=1").unwrap();
        assert_eq!(at.join("/z").unwrap().to_string(), "https://a.com/z");
        assert_eq!(at.join("z").unwrap().to_string(), "https://a.com/x/z");
        assert_eq!(at.join("../z").unwrap().to_string(), "https://a.com/z");
        assert_eq!(at.join("//b.com/w").unwrap().to_string(), "https://b.com/w");
        assert_eq!(at.join("http://c.com").unwrap().to_string(), "http://c.com/");
        assert_eq!(Uri::parse("not an address"), None);
        assert_eq!(Uri::parse("mailto:a@b").unwrap().scheme(), "mailto");
    }
}
