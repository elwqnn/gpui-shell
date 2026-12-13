//! gpui ships a no-op HTTP client, so `img(url)` (album art) needs this one.

use std::sync::Arc;

use futures::{AsyncReadExt as _, FutureExt as _, future::BoxFuture};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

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

    // Redirects follow reqwest's default (up to 10), whatever the request asks.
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
            let response = request.send().await?;
            let (status, headers) = (response.status(), response.headers().clone());
            let mut out = Response::new(AsyncBody::from(response.bytes().await?));
            *out.status_mut() = status;
            *out.headers_mut() = headers;
            anyhow::Ok(out)
        });
        async move { task.await? }.boxed()
    }
}
