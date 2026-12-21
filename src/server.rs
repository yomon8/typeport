use crate::{auth::Device, input, platform::MODE, web};
use axum::{
    Json,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
#[derive(Clone)]
pub struct State {
    pub stopping: tokio::sync::watch::Receiver<()>,
    pub device: Arc<Mutex<Device>>,
    pub input: input::Input,
    pub pc: String,
    pub paste: bool,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    code: String,
}
fn error(code: &str) -> Response {
    let status = match code {
        "origin" | "pair_failed" => 403,
        "method" => 405,
        "not_found" => 404,
        "content_type" => 415,
        "unauthorized" => 401,
        "too_large" => 413,
        "invalid_json" | "invalid_input" => 400,
        "target_changed" | "id_conflict" => 409,
        "multiline" => 422,
        "busy" => 429,
        "storage" => 500,
        _ => 503,
    };
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"error":code})),
    )
        .into_response()
}
// Serde also accepts positional arrays for structs. The HTTP contract requires objects.
fn decode<T: serde::de::DeserializeOwned>(body: &[u8]) -> crate::Result<T> {
    if body.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err("invalid_json");
    }
    serde_json::from_slice(body).map_err(|_| "invalid_json")
}

async fn dispatch(state: &State, origin: &str, req: Request<Body>) -> crate::Result<Response> {
    let (r, body) = req.into_parts();
    let h = &r.headers;
    let one = |name: &str| {
        let mut v = h.get_all(name).iter();
        let a = v.next()?.to_str().ok()?;
        v.next().is_none().then_some(a)
    };
    if one("host") != origin.split_once("://").map(|v| v.1)
        || h.contains_key("origin") && one("origin") != Some(origin)
    {
        return Err("origin");
    }
    let path = r.uri.path();
    let write = match path {
        "/api/pair" | "/api/input" | "/api/clipboard" => true,
        "/api/target" | "/api/status" => false,
        _ => {
            if !path.starts_with("/api/") && matches!(r.method.as_str(), "GET" | "HEAD") {
                return web::asset(path).ok_or("not_found");
            }
            return Err("not_found");
        }
    };
    if r.method != if write { "POST" } else { "GET" } {
        return Err("method");
    }
    if write {
        if one("origin") != Some(origin) || one("x-typeport") != Some("1") {
            return Err("origin");
        }
        if !one("content-type")
            .and_then(|v| v.parse::<mime::Mime>().ok())
            .is_some_and(|v| v.essence_str() == "application/json")
        {
            return Err("content_type");
        }
    }
    let secure = origin.starts_with("https:");
    let name = format!("{}typeport_{MODE}", if secure { "__Host-" } else { "" });
    let read = async {
        tokio::time::timeout(Duration::from_secs(5), to_bytes(body, 128 * 1024))
            .await
            .map_err(|_| "timeout")?
            .map_err(|_| "too_large")
    };
    let device = || state.device.lock().map_err(|_| "storage");
    if path == "/api/pair" {
        let p: Pair = decode(&read.await?)?;
        let t = device()?.pair(origin, &p.code)?;
        return Ok((
            [(
                "set-cookie",
                format!(
                    "{name}={t}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000{}",
                    if secure { "; Secure" } else { "" }
                ),
            )],
            Json(json!({"action":"paired"})),
        )
            .into_response());
    }
    let token = one("cookie")
        .and_then(|c| {
            c.split(';')
                .filter_map(|v| v.trim().split_once('='))
                .find(|(k, _)| *k == name)
        })
        .ok_or("unauthorized")?
        .1;
    if !device()?.check(origin, token) {
        return Err("unauthorized");
    }
    if path == "/api/status" {
        return Ok(Json(json!({"pc":state.pc,"mode":MODE,"paste":state.paste})).into_response());
    }
    let until = Instant::now() + Duration::from_secs(3);
    let job = if write {
        let req: input::Request = decode(&read.await?)?;
        if !device()?.check(origin, token) {
            return Err("unauthorized");
        }
        Some(
            req.validate(path == "/api/input")
                .map_err(|_| "invalid_input")?,
        )
    } else {
        None
    };
    match input::submit(&state.input, job, until).await {
        Ok(value) => Ok(Json(value).into_response()),
        Err(e) => Ok(error(&e.to_string())),
    }
}
pub async fn serve<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(
    io: S,
    state: State,
    origin: String,
) {
    // Refresh the response deadline on each request, never on partial headers.
    let activity = tokio::sync::Notify::new();
    let service = hyper::service::service_fn(|r: Request<hyper::body::Incoming>| {
        activity.notify_one();
        let state = state.clone();
        let origin = origin.clone();
        async move {
            let mut resp = dispatch(&state, &origin, r.map(Body::new))
                .await
                .unwrap_or_else(error);
            for (k, v) in [
                ("cache-control", "no-store"),
                ("x-content-type-options", "nosniff"),
                ("referrer-policy", "no-referrer"),
                ("cross-origin-resource-policy", "same-origin"),
                (
                    "content-security-policy",
                    "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'none'",
                ),
            ] {
                resp.headers_mut().insert(k, v.parse().unwrap());
            }
            Ok::<_, std::convert::Infallible>(resp)
        }
    });
    let mut b = hyper::server::conn::http1::Builder::new();
    b.keep_alive(true)
        .max_buf_size(16384)
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(3));
    let connection = b.serve_connection(hyper_util::rt::TokioIo::new(io), service);
    tokio::pin!(connection);
    let mut stopping = state.stopping.clone();
    let mut draining = false;
    loop {
        tokio::select! {
            biased;
            _ = stopping.changed(), if !draining => {
                // Stop accepting new requests on existing sockets at Ctrl+C.
                draining = true;
                connection.as_mut().graceful_shutdown();
            }
            result = &mut connection => {
                // An idle keep-alive connection normally hits the header timeout.
                // Never print the underlying error, which may contain request data.
                if let Err(e) = result
                    && !e.is_timeout() && !e.is_incomplete_message() && !e.is_parse()
                {
                    eprintln!("HTTP connection failed.");
                }
                break;
            }
            _ = activity.notified() => continue,
            _ = tokio::time::sleep(Duration::from_secs(10)) => {
                eprintln!("HTTP connection timed out.");
                break;
            }
        }
    }
}
#[cfg(all(test, feature = "mock"))]
#[tokio::test]
async fn access() {
    let dir = tempfile::tempdir().unwrap();
    let d = Device::open(dir.path().join("d"), false).unwrap();
    let code = d.code.clone().unwrap();
    let state = State {
        stopping: tokio::sync::watch::channel(()).1,
        device: Arc::new(Mutex::new(d)),
        pc: "pc".into(),
        input: input::start(crate::platform::Backend::init().unwrap()),
        paste: true,
    };
    let origin = "https://example.org";
    let call = |path: &str| {
        Request::builder()
            .method("POST")
            .uri(path)
            .header("host", "example.org")
            .header("origin", origin)
            .header("x-typeport", "1")
            .header("content-type", "application/json")
    };
    assert!(decode::<Pair>(br#"["123456"]"#).is_err());
    let pair = || Body::from(json!({"code":code}).to_string());
    assert_eq!(
        dispatch(
            &state,
            origin,
            call("/api/pair")
                .header("origin", origin)
                .body(pair())
                .unwrap()
        )
        .await
        .unwrap_err(),
        "origin"
    );
    assert_eq!(
        dispatch(
            &state,
            origin,
            call("/api/input").body(Body::empty()).unwrap()
        )
        .await
        .unwrap_err(),
        "unauthorized"
    );
    let r = dispatch(&state, origin, call("/api/pair").body(pair()).unwrap())
        .await
        .unwrap();
    let c = r.headers()["set-cookie"].to_str().unwrap();
    assert!(
        c.starts_with("__Host-typeport_mock=")
            && c.contains("HttpOnly")
            && c.contains("SameSite=Strict")
            && c.contains("Secure")
    );
    let write = |data: Body| {
        call("/api/clipboard")
            .header("cookie", c.split(';').next().unwrap())
            .body(data)
            .unwrap()
    };
    for body in [
        r#"{"text":"a","text":"b","request_id":"x"}"#,
        r#"{"text":"\ud800","request_id":"x"}"#,
        r#"{"text":"a","key":"enter","request_id":"x"}"#,
        "{}{}",
    ] {
        assert_eq!(
            dispatch(&state, origin, write(body.into()))
                .await
                .unwrap_err(),
            "invalid_json"
        )
    }
    assert_eq!(
        dispatch(&state, origin, write(vec![0; 131073].into()))
            .await
            .unwrap_err(),
        "too_large"
    );
}

#[cfg(all(test, feature = "mock"))]
#[tokio::test]
async fn shutdown_closes_idle_keep_alive_socket() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempfile::tempdir().unwrap();
    let (shutdown, stopping) = tokio::sync::watch::channel(());
    let state = State {
        stopping,
        device: Arc::new(Mutex::new(
            Device::open(dir.path().join("device"), false).unwrap(),
        )),
        pc: "pc".into(),
        input: input::start(crate::platform::Backend::init().unwrap()),
        paste: true,
    };
    let (mut client, socket) = tokio::io::duplex(16384);
    let task = tokio::spawn(serve(socket, state, "https://example.org".into()));
    client
        .write_all(b"GET / HTTP/1.1\r\nHost: example.org\r\n\r\n")
        .await
        .unwrap();
    let mut buf = [0; 32];
    client.read_exact(&mut buf).await.unwrap();
    assert!(buf.starts_with(b"HTTP/1.1 200"));
    assert!(!task.is_finished());
    drop(shutdown);
    tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .unwrap()
        .unwrap();
}
