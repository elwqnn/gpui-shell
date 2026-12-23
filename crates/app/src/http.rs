//! gpui ships a no-op HTTP client, so `img(url)` (album art) needs this one.

use std::sync::Arc;
use std::time::Duration;

use anyhow::ensure;
use futures::{AsyncReadExt as _, FutureExt as _, future::BoxFuture};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use ui::thumbnail::MAX_FETCH_BYTES;

/// Other programs choose the URLs, so a server gets this long for the whole
/// answer, redirects included.
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_REDIRECTS: usize = 5;

pub struct ReqwestClient {
    client: reqwest::Client,
    user_agent: HeaderValue,
    runtime: tokio::runtime::Handle,
}

impl ReqwestClient {
    /// Must be called inside the tokio runtime, which runs every request.
    pub fn new(user_agent: &'static str) -> anyhow::Result<Arc<Self>> {
        let user_agent = HeaderValue::from_static(user_agent);
        Ok(Arc::new(Self {
            client: reqwest::Client::builder()
                .user_agent(user_agent.clone())
                .timeout(TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
                .build()?,
            user_agent,
            runtime: tokio::runtime::Handle::current(),
        }))
    }
}

impl HttpClient for ReqwestClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    // Redirects follow the client's policy, whatever the request asks.
    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.client.clone();
        let task = self.runtime.spawn(async move {
            let (parts, mut body) = req.into_parts();
            let mut bytes = Vec::new();
            body.read_to_end(&mut bytes).await?;
            let mut request = client
                .request(parts.method, parts.uri.to_string())
                .headers(parts.headers);
            if !bytes.is_empty() {
                request = request.body(bytes);
            }
            let mut response = request.send().await?;
            let (status, headers) = (response.status(), response.headers().clone());
            let fits = |len: u64| len <= MAX_FETCH_BYTES;
            ensure!(response.content_length().is_none_or(fits), "body too large");
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                ensure!(fits((body.len() + chunk.len()) as u64), "body too large");
                body.extend_from_slice(&chunk);
            }
            let mut out = Response::new(AsyncBody::from(body));
            *out.status_mut() = status;
            *out.headers_mut() = headers;
            anyhow::Ok(out)
        });
        async move { task.await? }.boxed()
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn the_body_and_the_redirects_are_capped() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut request = String::new();
                let mut lines = BufReader::new(stream.try_clone().unwrap());
                while lines.read_line(&mut request).unwrap() > 2 {}
                let path = request.split(' ').nth(1).unwrap().to_owned();
                let head = match path.as_str() {
                    "/ok" => "200 OK\r\nContent-Length: 2\r\n\r\nok".to_owned(),
                    "/declared" => {
                        format!("200 OK\r\nContent-Length: {}\r\n\r\n", MAX_FETCH_BYTES + 1)
                    }
                    "/endless" => "200 OK\r\n\r\n".to_owned(),
                    "/file" => "302 Found\r\nLocation: file:///etc/hostname\r\n\r\n".to_owned(),
                    hops => {
                        let left: usize = hops[1..].parse().unwrap();
                        let next = match left {
                            1 => "ok".to_owned(),
                            _ => (left - 1).to_string(),
                        };
                        format!("302 Found\r\nLocation: /{next}\r\nContent-Length: 0\r\n\r\n")
                    }
                };
                let head = head.replacen("\r\n", "\r\nConnection: close\r\n", 1);
                let _ = write!(stream, "HTTP/1.1 {head}");
                while path == "/endless" && stream.write_all(&[0; 1 << 16]).is_ok() {}
            }
        });

        let client = ReqwestClient::new("test").unwrap();
        let get = async |path: &str| {
            let url = format!("http://{address}/{path}");
            let mut body = String::new();
            let response = client.get(&url, AsyncBody::empty(), true).await?;
            ensure!(response.status().is_success(), "{}", response.status());
            response.into_body().read_to_string(&mut body).await?;
            anyhow::Ok(body)
        };
        assert_eq!(get("ok").await.unwrap(), "ok");
        assert_eq!(get(&MAX_REDIRECTS.to_string()).await.unwrap(), "ok");
        assert!(get(&(MAX_REDIRECTS + 1).to_string()).await.is_err());
        for refused in ["declared", "endless", "file"] {
            assert!(get(refused).await.is_err(), "{refused}");
        }
    }
}
