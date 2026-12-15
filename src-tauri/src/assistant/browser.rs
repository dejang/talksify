use std::{
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::{Mutex, PoisonError, mpsc as std_mpsc},
    time::Duration,
};

use tokio::{
    sync::{mpsc, oneshot},
    task::JoinError,
};

type Job =
    Box<dyn FnOnce(Rc<obscura::Browser>) -> Pin<Box<dyn Future<Output = ()>>> + Send + 'static>;

#[derive(Debug, thiserror::Error)]
pub enum BrowserError {
    #[error("browser IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("browser worker exited during startup: {0}")]
    Startup(#[from] std_mpsc::RecvError),
    #[error("browser worker shut down")]
    ChannelClosed,
    #[error("browser worker lock poisoned")]
    LockPoisoned,
    #[error("browser task failed: {0}")]
    Task(#[from] JoinError),
    #[error("browser task dropped: {0}")]
    TaskDropped(#[from] oneshot::error::RecvError),
    #[error("browser request timed out: {0}")]
    Timeout(#[from] tokio::time::error::Elapsed),
    #[error("crawler error: {0}")]
    Obscura(#[from] obscura::Error),
}

impl From<mpsc::error::SendError<Job>> for BrowserError {
    fn from(_: mpsc::error::SendError<Job>) -> Self {
        Self::ChannelClosed
    }
}

impl<T> From<PoisonError<T>> for BrowserError {
    fn from(_: PoisonError<T>) -> Self {
        Self::LockPoisoned
    }
}

#[derive(Debug)]
pub(crate) struct PageSnapshot {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) html: String,
}

pub(crate) struct Browser {
    user_agent: String,
    tx: Mutex<Option<mpsc::UnboundedSender<Job>>>,
}

impl Browser {
    pub(crate) fn new(user_agent: impl Into<String>) -> Result<Self, BrowserError> {
        let browser = Self {
            user_agent: user_agent.into(),
            tx: Mutex::new(None),
        };
        let _ = browser.worker()?;
        Ok(browser)
    }

    pub(crate) fn close(&self) -> Result<(), BrowserError> {
        self.tx.lock()?.take();
        Ok(())
    }

    fn worker(&self) -> Result<mpsc::UnboundedSender<Job>, BrowserError> {
        let mut guard = self.tx.lock()?;
        if let Some(tx) = guard.as_ref()
            && !tx.is_closed()
        {
            return Ok(tx.clone());
        }

        let user_agent = self.user_agent.clone();
        let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
        let (ready_tx, ready_rx) = std_mpsc::sync_channel(1);

        std::thread::Builder::new()
            .name("obscura-browser".into())
            .spawn(move || {
                let init = (|| -> Result<_, BrowserError> {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let browser = obscura::Browser::builder()
                        .stealth(true)
                        .user_agent(&user_agent)
                        .build()?;
                    Ok((rt, Rc::new(browser)))
                })();

                let (rt, browser) = match init {
                    Ok(state) => {
                        if ready_tx.send(Ok(())).is_err() {
                            log::warn!("browser startup receiver dropped before ready");
                            return;
                        }
                        state
                    }
                    Err(err) => {
                        if ready_tx.send(Err(err)).is_err() {
                            log::warn!("browser startup receiver dropped before error delivery");
                        }
                        return;
                    }
                };

                let local = tokio::task::LocalSet::new();
                rt.block_on(local.run_until(async move {
                    while let Some(job) = rx.recv().await {
                        let browser = Rc::clone(&browser);
                        tokio::task::spawn_local(job(browser));
                    }
                }));
            })?;

        ready_rx.recv()??;
        *guard = Some(tx.clone());
        Ok(tx)
    }

    pub(crate) async fn run<F, Fut, T>(&self, f: F) -> Result<T, BrowserError>
    where
        F: FnOnce(Rc<obscura::Browser>) -> Fut + Send + 'static,
        Fut: Future<Output = T> + 'static,
        T: Send + 'static,
    {
        let (mut reply_tx, reply_rx) = oneshot::channel();
        let job: Job = Box::new(move |browser| {
            Box::pin(async move {
                let mut handle = tokio::task::spawn_local(async move { f(browser).await });
                tokio::select! {
                    res = &mut handle => {
                        let outcome = match res {
                            Ok(val) => Ok(val),
                            Err(err) => {
                                log::error!("browser task failed: {err}");
                                Err(BrowserError::from(err))
                            }
                        };
                        if reply_tx.send(outcome).is_err() {
                            log::debug!("browser caller dropped before receiving result");
                        }
                    }
                    () = reply_tx.closed() => {
                        handle.abort();
                    }
                }
            })
        });

        self.worker()?.send(job)?;
        reply_rx.await?
    }

    pub(crate) async fn fetch_page(
        &self,
        url: impl Into<String>,
        timeout: Duration,
    ) -> Result<PageSnapshot, BrowserError> {
        let url = url.into();
        let fut = self.run(move |browser| async move {
            let mut page = browser.new_page().await?;
            page.goto(&url).await?;
            Ok::<_, BrowserError>(PageSnapshot {
                url: page.url(),
                title: page
                    .evaluate("document.title")
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                html: page.content(),
            })
        });

        tokio::time::timeout(timeout, fut).await??
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::{Arc, Once},
        time::Instant,
    };

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        sync::{Notify, watch},
        task::JoinHandle,
    };

    use super::*;

    static ALLOW_PRIVATE_NETWORK: Once = Once::new();

    #[derive(Clone)]
    enum Route {
        Html(String),
        Text(String),
        Stall(Option<Arc<Notify>>),
    }

    struct TestServer {
        base_url: String,
        shutdown: Option<watch::Sender<bool>>,
        task: JoinHandle<()>,
    }

    impl TestServer {
        async fn start(routes: HashMap<String, Route>) -> std::io::Result<Self> {
            ALLOW_PRIVATE_NETWORK.call_once(|| unsafe {
                std::env::set_var("OBSCURA_ALLOW_PRIVATE_NETWORK", "1");
            });

            let listener = TcpListener::bind("127.0.0.1:0").await?;
            let addr = listener.local_addr()?;
            let routes = Arc::new(routes);
            let (shutdown_tx, shutdown_rx) = watch::channel(false);

            let task = tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let routes = Arc::clone(&routes);
                    let shutdown_rx = shutdown_rx.clone();
                    tokio::spawn(async move {
                        Self::serve_connection(stream, &routes, shutdown_rx).await;
                    });
                }
            });

            Ok(Self {
                base_url: format!("http://{addr}"),
                shutdown: Some(shutdown_tx),
                task,
            })
        }

        fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base_url)
        }

        async fn serve_connection(
            mut stream: TcpStream,
            routes: &HashMap<String, Route>,
            mut shutdown_rx: watch::Receiver<bool>,
        ) {
            let mut buf = Vec::new();
            let mut chunk = [0_u8; 1024];
            loop {
                match stream.read(&mut chunk).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= 8192 {
                            break;
                        }
                    }
                }
            }

            let request = String::from_utf8_lossy(&buf);
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");

            let response = match routes.get(path) {
                Some(Route::Html(body)) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                Some(Route::Text(body)) => format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ),
                Some(Route::Stall(entered)) => {
                    if let Some(entered) = entered {
                        entered.notify_one();
                    }
                    let _ = shutdown_rx.changed().await;
                    return;
                }
                None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_string(),
            };

            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.shutdown.take();
            self.task.abort();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fetch_page_executes_async_javascript_from_multi_thread_runtime() {
        let html = "<!doctype html><html><head><title>Initial Title</title></head><body><main id=\"content\">initial</main><script>fetch(\"/data\").then((r) => r.text()); setTimeout(() => { document.body.dataset.timer = \"done\"; }, 0); Promise.resolve().then(() => { document.title = \"Async Page Ready\"; document.getElementById(\"content\").textContent = \"rendered-by-script\"; });</script></body></html>";
        let server = TestServer::start(HashMap::from([
            ("/page".to_string(), Route::Html(html.to_string())),
            (
                "/data".to_string(),
                Route::Text("async-payload-ready".to_string()),
            ),
        ]))
        .await
        .expect("local test server binds");

        let browser = Browser::new("talksify-test").expect("browser starts");
        let page_url = server.url("/page");
        let snapshot = browser
            .fetch_page(page_url.clone(), Duration::from_secs(10))
            .await
            .expect("fetch_page succeeds");

        assert_eq!(snapshot.url, page_url);
        assert_eq!(snapshot.title, "Async Page Ready");
        assert!(snapshot.html.contains("rendered-by-script"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fetch_page_times_out_on_stalled_endpoint_and_recovers() {
        let fast_html = "<!doctype html><html><head><title>Fast Page</title></head><body><p>fast-body</p></body></html>";
        let server = TestServer::start(HashMap::from([
            ("/stall".to_string(), Route::Stall(None)),
            ("/fast".to_string(), Route::Html(fast_html.to_string())),
        ]))
        .await
        .expect("local test server binds");

        let browser = Browser::new("talksify-test").expect("browser starts");
        let stalled = browser
            .fetch_page(server.url("/stall"), Duration::from_millis(250))
            .await;
        assert!(
            matches!(stalled, Err(BrowserError::Timeout(_))),
            "expected timeout error, got {stalled:?}"
        );

        let fast_url = server.url("/fast");
        let snapshot = browser
            .fetch_page(fast_url.clone(), Duration::from_secs(10))
            .await
            .expect("subsequent fetch_page succeeds");

        assert_eq!(snapshot.url, fast_url);
        assert_eq!(snapshot.title, "Fast Page");
        assert!(snapshot.html.contains("fast-body"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn run_returns_error_on_panicking_job_and_recovers() {
        let browser = Browser::new("talksify-test").expect("browser starts");

        let failed: Result<(), BrowserError> = browser
            .run(|_browser| async {
                panic!("simulated browser job panic");
            })
            .await;
        assert!(failed.is_err());

        let recovered = browser
            .run(|_browser| async { 42_u32 })
            .await
            .expect("subsequent run succeeds");
        assert_eq!(recovered, 42);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn close_resets_session_state_is_idempotent_and_recovers() {
        let write_html = "<!doctype html><html><head><title>Write</title></head><body><script>localStorage.setItem(\"session_key\", \"persisted-value\"); document.title = localStorage.getItem(\"session_key\") || \"missing\";</script></body></html>";
        let read_html = "<!doctype html><html><head><title>Read</title></head><body><script>document.title = localStorage.getItem(\"session_key\") || \"missing\";</script></body></html>";
        let server = TestServer::start(HashMap::from([
            ("/write".to_string(), Route::Html(write_html.to_string())),
            ("/read".to_string(), Route::Html(read_html.to_string())),
        ]))
        .await
        .expect("local test server binds");

        let browser = Browser::new("talksify-test").expect("browser starts");
        let written = browser
            .fetch_page(server.url("/write"), Duration::from_secs(10))
            .await
            .expect("write fetch_page succeeds");
        assert_eq!(written.title, "persisted-value");

        let read_url = server.url("/read");
        let before_close = browser
            .fetch_page(read_url.clone(), Duration::from_secs(10))
            .await
            .expect("read fetch_page before close succeeds");
        assert_eq!(before_close.title, "persisted-value");

        browser.close().expect("first close succeeds");
        browser
            .close()
            .expect("second close succeeds when already closed");

        let after_close = browser
            .fetch_page(read_url.clone(), Duration::from_secs(10))
            .await
            .expect("read fetch_page after close succeeds");
        assert_eq!(after_close.url, read_url);
        assert_eq!(after_close.title, "missing");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn close_cancels_in_flight_fetch_page_and_recovers() {
        let stall_entered = Arc::new(Notify::new());
        let fast_html = "<!doctype html><html><head><title>Fast Page</title></head><body><p>fast-body</p></body></html>";
        let server = TestServer::start(HashMap::from([
            (
                "/stall".to_string(),
                Route::Stall(Some(Arc::clone(&stall_entered))),
            ),
            ("/fast".to_string(), Route::Html(fast_html.to_string())),
        ]))
        .await
        .expect("local test server binds");

        let browser = Arc::new(Browser::new("talksify-test").expect("browser starts"));
        let stall_browser = Arc::clone(&browser);
        let stall_url = server.url("/stall");
        let in_flight = tokio::spawn(async move {
            stall_browser
                .fetch_page(stall_url, Duration::from_secs(10))
                .await
        });

        tokio::time::timeout(Duration::from_secs(5), stall_entered.notified())
            .await
            .expect("in-flight request reached stalled endpoint");

        let closed_at = Instant::now();
        browser.close().expect("close succeeds");

        let stalled = in_flight.await.expect("in-flight task did not panic");
        let elapsed = closed_at.elapsed();
        assert!(
            elapsed < Duration::from_secs(3),
            "expected in-flight fetch_page to terminate promptly after close, took {elapsed:?}"
        );
        assert!(
            matches!(stalled, Err(ref err) if !matches!(err, BrowserError::Timeout(_))),
            "expected non-timeout error after close, got {stalled:?}"
        );

        let fast_url = server.url("/fast");
        let snapshot = browser
            .fetch_page(fast_url.clone(), Duration::from_secs(10))
            .await
            .expect("subsequent fetch_page succeeds");

        assert_eq!(snapshot.url, fast_url);
        assert_eq!(snapshot.title, "Fast Page");
        assert!(snapshot.html.contains("fast-body"));
    }
}
