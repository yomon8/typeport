use axum::response::{IntoResponse, Response};
static DIST: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/web/dist");
pub fn asset(path: &str) -> Option<Response> {
    let path = if path == "/" {
        "index.html"
    } else {
        path.strip_prefix('/')?
    };
    if path.contains("..") || path.contains('\\') {
        return None;
    }
    let file = DIST.get_file(path)?;
    let kind = match path.rsplit('.').next()? {
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "svg" => "image/svg+xml",
        _ => "text/plain",
    };
    Some(([("content-type", kind)], file.contents()).into_response())
}
