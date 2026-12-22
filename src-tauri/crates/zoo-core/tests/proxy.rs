//! Downloads through the proxy pool. The fixture server doubles as an HTTP proxy for its own
//! URLs and records which requests arrived in proxy (absolute-URI) form.

mod common;

use common::{expected, Fixture};
use std::sync::Arc;
use std::time::Duration;
use zoo_core::proxy_pool::{ProxyPool, ProxyStatus};
use zoo_core::transfer::RetryPolicy;
use zoo_core::{AddRequest, AutoRetry, Config, CoreError, DownloadManager, StartMode, TaskState};

fn config() -> Config {
    Config {
        max_concurrent: Some(2),
        connections_per_task: 4,
        min_split: 64 * 1024,
        speed_limit: None,
        away_limit: Default::default(),
        auto_retry: AutoRetry { enabled: false, max_attempts: 0, interval: Duration::from_millis(10) },
        transfer_retry: RetryPolicy { max_attempts: 4, base_delay: Duration::from_millis(5), max_delay: Duration::from_millis(10) },
        user_agent: None,
        categories: Default::default(),
        sites: Default::default(),
    }
}

async fn download(m: &DownloadManager, url: String, dir: &std::path::Path) -> zoo_core::Task {
    let id = m.add(AddRequest { url, filename: None, dir: dir.into(), subfolder: String::new(), start: StartMode::Now, headers: Vec::new(), tags: None, answers: Default::default(), note: String::new(), page_url: None }).await.unwrap().id;
    for _ in 0..500 {
        let t = m.list().await.unwrap().into_iter().find(|t| t.id == id).unwrap();
        if matches!(t.state, TaskState::Completed | TaskState::Failed) {
            return t;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("download did not finish");
}

#[tokio::test]
async fn segments_are_spread_across_proxies() {
    let fx = Fixture::start().await;
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap());
    // Two pool entries that both reach the fixture: "127.0.0.1" and "localhost".
    pool.import(&format!("127.0.0.1:{0}\nlocalhost:{0}", fx.addr.port()));
    let m = DownloadManager::start(config(), store.path(), pool.clone()).unwrap();

    let size = 512 * 1024;
    let task = download(&m, fx.url(&format!("/file/{size}")), dir.path()).await;

    assert_eq!(task.state, TaskState::Completed);
    assert!(std::fs::read(task.final_path.unwrap()).unwrap() == expected(size));
    assert!(fx.requests().iter().all(|r| r.proxied), "every request went through a proxy");
    let used: Vec<_> = pool.list().into_iter().map(|p| (p.host, p.successful_requests, p.status)).collect();
    assert!(used.iter().all(|(_, ok, status)| *ok > 0 && *status == ProxyStatus::Active), "{used:?}");
}

#[tokio::test]
async fn dead_proxy_is_blacklisted_and_direct_fallback_finishes_the_job() {
    let fx = Fixture::start().await;
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dead_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    }; // closed again: connections are refused
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap().with_failure_limit(2));
    pool.import(&format!("127.0.0.1:{dead_port}"));
    let m = DownloadManager::start(config(), store.path(), pool.clone()).unwrap();

    let task = download(&m, fx.url("/file/100000"), dir.path()).await;

    assert_eq!(task.state, TaskState::Completed);
    assert_eq!(pool.list()[0].status, ProxyStatus::Blacklisted);
    assert!(fx.requests().iter().all(|r| !r.proxied), "the fixture was reached directly");
}

#[tokio::test]
async fn without_fallback_a_dead_pool_fails_the_task() {
    let fx = Fixture::start().await;
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dead_port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap().with_failure_limit(1));
    pool.import(&format!("127.0.0.1:{dead_port}"));
    pool.set_fallback_direct(false);
    let m = DownloadManager::start(config(), store.path(), pool.clone()).unwrap();

    let task = download(&m, fx.url("/file/1000"), dir.path()).await;

    assert_eq!(task.state, TaskState::Failed);
    assert!(matches!(task.error, Some(CoreError::NoConnection(_))), "{:?}", task.error);
    assert!(fx.requests().is_empty());
}

#[test]
fn a_chosen_proxy_is_used_alone_until_it_is_removed() {
    let store = tempfile::tempdir().unwrap();
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap());
    pool.import("127.0.0.1:1\n127.0.0.1:2");
    let second = pool.list()[1].id.to_string();
    let only = ProxyPool::only(&pool, &second);
    for _ in 0..3 {
        assert_eq!(only.acquire().unwrap().proxy.as_deref(), Some(second.as_str()));
    }
    pool.remove(second.parse().unwrap()).unwrap();
    assert!(matches!(only.acquire(), Err(CoreError::NoConnection(_))));
}

/// A SOCKS5 proxy that wants user `me`, password `p@ss`: what it was asked to connect to
/// (a name for `socks5h`, an address for `socks5`), and how many logins it refused.
struct Socks {
    port: u16,
    targets: Arc<std::sync::Mutex<Vec<String>>>,
    refused: Arc<std::sync::atomic::AtomicUsize>,
}

async fn socks_proxy() -> Socks {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let targets = Arc::new(std::sync::Mutex::new(Vec::new()));
    let refused = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (seen, no) = (targets.clone(), refused.clone());
    tokio::spawn(async move {
        loop {
            let (mut c, _) = listener.accept().await.unwrap();
            let (seen, no) = (seen.clone(), no.clone());
            tokio::spawn(async move {
                let mut head = [0u8; 2];
                c.read_exact(&mut head).await?;
                let mut methods = vec![0u8; head[1] as usize];
                c.read_exact(&mut methods).await?;
                c.write_all(&[5, 2]).await?; // user name and password
                let field = |len: usize| vec![0u8; len];
                let mut ver_len = [0u8; 2];
                c.read_exact(&mut ver_len).await?;
                let mut user = field(ver_len[1] as usize);
                c.read_exact(&mut user).await?;
                let mut plen = [0u8; 1];
                c.read_exact(&mut plen).await?;
                let mut pass = field(plen[0] as usize);
                c.read_exact(&mut pass).await?;
                if (user.as_slice(), pass.as_slice()) != (b"me".as_slice(), b"p@ss".as_slice()) {
                    no.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return c.write_all(&[1, 1]).await;
                }
                c.write_all(&[1, 0]).await?;
                let mut req = [0u8; 4];
                c.read_exact(&mut req).await?;
                let host = match req[3] {
                    1 => {
                        let mut ip = [0u8; 4];
                        c.read_exact(&mut ip).await?;
                        std::net::Ipv4Addr::from(ip).to_string()
                    }
                    3 => {
                        let mut len = [0u8; 1];
                        c.read_exact(&mut len).await?;
                        let mut name = field(len[0] as usize);
                        c.read_exact(&mut name).await?;
                        String::from_utf8(name).unwrap()
                    }
                    _ => return Ok(()),
                };
                let mut port = [0u8; 2];
                c.read_exact(&mut port).await?;
                let port = u16::from_be_bytes(port);
                seen.lock().unwrap().push(host.clone());
                let mut upstream = tokio::net::TcpStream::connect((host.as_str(), port)).await?;
                c.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await?;
                tokio::io::copy_bidirectional(&mut c, &mut upstream).await.map(|_| ())
            });
        }
    });
    Socks { port, targets, refused }
}

#[tokio::test]
async fn downloads_go_through_a_socks5_proxy_with_a_password() {
    let fx = Fixture::start().await;
    let socks = socks_proxy().await;
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap());
    pool.import(&format!("socks5h://me:p%40ss@127.0.0.1:{}", socks.port));
    pool.set_fallback_direct(false);
    let m = DownloadManager::start(config(), store.path(), pool.clone()).unwrap();

    let size = 256 * 1024;
    let url = fx.url(&format!("/file/{size}")).replace("127.0.0.1", "localhost");
    let task = download(&m, url, dir.path()).await;
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    assert!(std::fs::read(task.final_path.unwrap()).unwrap() == expected(size));
    // socks5h: the proxy got the name, not an address resolved here.
    let targets = socks.targets.lock().unwrap().clone();
    assert!(!targets.is_empty() && targets.iter().all(|t| t == "localhost"), "{targets:?}");
    assert_eq!(socks.refused.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_wrong_socks_password_fails_the_download_with_no_fallback() {
    let fx = Fixture::start().await;
    let socks = socks_proxy().await;
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let pool = Arc::new(ProxyPool::open(store.path().join("proxies.json")).unwrap());
    pool.import(&format!("socks5://me:wrong@127.0.0.1:{}", socks.port));
    pool.set_fallback_direct(false);
    let m = DownloadManager::start(config(), store.path(), pool.clone()).unwrap();
    let task = download(&m, fx.url("/file/1000"), dir.path()).await;
    assert_eq!(task.state, TaskState::Failed);
    assert!(socks.refused.load(std::sync::atomic::Ordering::Relaxed) > 0);
    assert!(fx.requests().is_empty(), "nothing reached the site directly");
}
