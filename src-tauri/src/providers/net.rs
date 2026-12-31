//! A request its service never answered, told apart from one it answered
//! badly (#145, #156): after a wake from sleep the network can take a few
//! seconds to come back, and that is not a problem to report.

use std::error::Error;
use std::io;

use super::ProviderError;

/// A failed request as a `ProviderError`: `Offline` when the tool's server
/// name did not resolve, no connection opened or the time ran out, else `Io`
/// with `what` and the error, as before.
pub(super) fn request_error(tool: &str, err: &ureq::Error, what: &str) -> ProviderError {
    offline(tool, err).unwrap_or_else(|| ProviderError::Io(format!("{what}: {err}")))
}

/// A reply whose body could not be read: `Offline` when the time ran out
/// halfway, else `Parse` with `what` and the error.
pub(super) fn body_error(tool: &str, err: &io::Error, what: &str) -> ProviderError {
    if timed_out(err) {
        no_answer(tool)
    } else {
        ProviderError::Parse(format!("{what}: {err}"))
    }
}

fn offline(tool: &str, err: &ureq::Error) -> Option<ProviderError> {
    let ureq::Error::Transport(transport) = err else {
        return None;
    };
    if !matches!(
        transport.kind(),
        ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed
    ) {
        // "timed out reading response" does not mean the service was slow:
        // ureq says the same when the name lookup used up the time.
        return transport
            .source()
            .and_then(|source| source.downcast_ref::<io::Error>())
            .is_some_and(timed_out)
            .then(|| no_answer(tool));
    }
    let host = transport
        .url()
        .and_then(|url| url.host_str())
        .unwrap_or("its server");
    Some(ProviderError::Offline(format!(
        "No connection to {tool}: {host} could not be reached."
    )))
}

fn no_answer(tool: &str) -> ProviderError {
    ProviderError::Offline(format!("{tool} did not answer in time."))
}

/// Unix reports a socket's read timeout as `WouldBlock`, Windows as `TimedOut`.
fn timed_out(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener};
    use std::time::Duration;

    const SHORT: Duration = Duration::from_millis(300);

    fn failed(url: &str) -> ureq::Error {
        ureq::get(url)
            .timeout(Duration::from_secs(5))
            .call()
            .expect_err("this request cannot succeed")
    }

    /// A server on this computer that takes one request, sends `reply` and
    /// then says nothing more until the client gives up.
    fn stalls_after(reply: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(reply.as_bytes());
            while stream.read(&mut request).is_ok_and(|n| n > 0) {}
        });
        addr
    }

    fn assert_no_answer(err: &ProviderError) {
        assert!(matches!(err, ProviderError::Offline(_)), "{err:?}");
        assert_eq!(err.to_string(), "Cursor did not answer in time.");
    }

    #[test]
    fn a_name_that_does_not_resolve_is_offline() {
        // .invalid never resolves (RFC 2606), with or without a network.
        let err = offline("Cursor", &failed("https://tokai-test.invalid/usage")).expect("offline");
        assert!(matches!(err, ProviderError::Offline(_)));
        assert_eq!(
            err.to_string(),
            "No connection to Cursor: tokai-test.invalid could not be reached."
        );
    }

    #[test]
    fn a_refused_connection_is_offline() {
        let err = offline("Codex", &failed("http://127.0.0.1:9/usage")).expect("offline");
        assert!(matches!(err, ProviderError::Offline(_)));
    }

    #[test]
    fn a_server_that_never_answers_is_offline() {
        let err = ureq::get(&format!("http://{}/usage", stalls_after("")))
            .timeout(SHORT)
            .call()
            .expect_err("no answer");
        assert_no_answer(&request_error("Cursor", &err, "request failed"));
    }

    #[test]
    fn a_name_lookup_that_uses_up_the_time_is_offline() {
        // Issue 156: ureq does not stop a lookup that runs past the time; it
        // connects, then blames the response.
        let server = stalls_after("");
        let agent = ureq::AgentBuilder::new()
            .resolver(move |_: &str| {
                std::thread::sleep(SHORT * 2);
                Ok(vec![server])
            })
            .build();
        let err = agent
            .get("http://api2.cursor.sh/usage")
            .timeout(SHORT)
            .call()
            .expect_err("too late");
        assert!(
            err.to_string().contains("timed out reading response"),
            "{err} / {err:?}"
        );
        assert_no_answer(&request_error("Cursor", &err, "request failed"));
    }

    #[test]
    fn a_reply_that_stops_halfway_is_offline() {
        let addr = stalls_after("HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{\"usage\":");
        let err = ureq::get(&format!("http://{addr}/usage"))
            .timeout(SHORT)
            .call()
            .expect("the headers arrive")
            .into_json::<serde_json::Value>()
            .expect_err("the body does not");
        assert_no_answer(&body_error("Cursor", &err, "usage json"));
    }

    #[test]
    fn a_reply_that_is_not_json_is_still_a_problem() {
        let err = ureq::Response::new(200, "OK", "<html>")
            .unwrap()
            .into_json::<serde_json::Value>()
            .expect_err("not json");
        let err = body_error("Cursor", &err, "usage json");
        assert!(matches!(err, ProviderError::Parse(_)), "{err:?}");
    }

    #[test]
    fn an_http_error_is_not_offline() {
        let answered =
            ureq::Error::Status(500, ureq::Response::new(500, "Server Error", "").unwrap());
        assert!(offline("Cursor", &answered).is_none());
    }
}
