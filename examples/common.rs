//! Shared by the examples: an HTTP client for GPUI image loading.
//!
//! GPUI ships only a client that refuses every request, so a host installs
//! one with `cx.set_http_client(...)`. Each request blocks a thread of its
//! own (ureq), which is plenty for a demo's handful of images.

#![allow(dead_code)]

pub struct UreqClient;

impl http_client::HttpClient for UreqClient {
    fn user_agent(&self) -> Option<&http_client::http::HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&http_client::Url> {
        None
    }

    fn send(
        &self,
        req: http_client::http::Request<http_client::AsyncBody>,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<http_client::Response<http_client::AsyncBody>>> {
        let uri = req.uri().to_string();
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = (|| -> anyhow::Result<_> {
                let mut response = ureq::get(&uri).call()?;
                let status = response.status();
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(32 << 20)
                    .read_to_vec()?;
                Ok(http_client::Response::builder()
                    .status(status.as_u16())
                    .body(http_client::AsyncBody::from(bytes))?)
            })();
            tx.send(result).ok();
        });
        Box::pin(async move { rx.await? })
    }
}
