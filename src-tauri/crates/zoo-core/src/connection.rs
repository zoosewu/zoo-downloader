//! Where HTTP connections come from.
//!
//! Every transfer worker asks a `ConnectionSource` for a client before each request and
//! reports how it went. Adapters: `Direct` (one shared client) and the proxy pool (Phase 2d).
//! Both leave from the address `Network` says (the network adapter the user chose).

use crate::error::CoreError;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest gap allowed between two reads before a connection counts as stalled.
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);
const USER_AGENT: &str = concat!("zoo-downloader/", env!("CARGO_PKG_VERSION"));

/// A client to use for one request, plus what the source needs to score the outcome.
#[derive(Clone)]
pub struct Lease {
    pub client: reqwest::Client,
    /// Which proxy served this lease, if any.
    pub proxy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Success { latency: Duration },
    Failure,
}

pub trait ConnectionSource: Send + Sync {
    fn acquire(&self) -> Result<Lease, CoreError>;
    fn report(&self, lease: &Lease, outcome: Outcome);
}

/// Client settings shared by every adapter. No total timeout: bodies may stream for hours.
///
/// HTTP/1.1 only. Segments are meant to travel on separate connections, which HTTP/2 would fold
/// into one; and Google's servers reset HTTP/2 streams from a client that sends a browser's
/// User-Agent without a browser's HTTP/2 fingerprint (seen with tasks from the browser extension).
pub fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .http1_only()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .user_agent(USER_AGENT)
}

/// Which local address connections leave from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Bind {
    /// Whichever the system routes through.
    #[default]
    Any,
    Address(IpAddr),
    /// The chosen adapter (by name) is not there now: connections fail rather than leave
    /// through another one.
    Missing(String),
}

/// The local address every client of a source is built with. Changing it makes the sources
/// build new clients for their next requests.
#[derive(Debug, Default)]
pub struct Network {
    bind: RwLock<Bind>,
    generation: AtomicU64,
}

impl Network {
    /// Returns whether it changed.
    pub fn set(&self, bind: Bind) -> bool {
        let mut current = self.bind.write().unwrap();
        if *current == bind {
            return false;
        }
        *current = bind;
        self.generation.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn bind(&self) -> Bind {
        self.bind.read().unwrap().clone()
    }

    /// Bumped by every change.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// `client_builder` leaving from the chosen address.
    pub fn builder(&self) -> Result<reqwest::ClientBuilder, CoreError> {
        match self.bind() {
            Bind::Any => Ok(client_builder()),
            Bind::Address(address) => Ok(client_builder().local_address(address)),
            Bind::Missing(name) => Err(CoreError::NoConnection(format!("the network adapter {name:?} is not available"))),
        }
    }
}

/// Connect straight to the origin.
pub struct Direct {
    network: Arc<Network>,
    /// Built for this generation of `network`.
    client: Mutex<Option<(u64, reqwest::Client)>>,
}

impl Direct {
    /// From whichever address the system picks.
    pub fn new() -> Result<Self, CoreError> {
        Ok(Self::on(Arc::new(Network::default())))
    }

    /// From the address `network` says, now and after it changes.
    pub fn on(network: Arc<Network>) -> Self {
        Self { network, client: Mutex::new(None) }
    }
}

impl ConnectionSource for Direct {
    fn acquire(&self) -> Result<Lease, CoreError> {
        let generation = self.network.generation();
        let mut cached = self.client.lock().unwrap();
        if let Some((built, client)) = cached.as_ref().filter(|(built, _)| *built == generation) {
            let _ = built;
            return Ok(Lease { client: client.clone(), proxy: None });
        }
        let client = self
            .network
            .builder()?
            .build()
            .map_err(|e| CoreError::Network(format!("cannot build HTTP client: {e}")))?;
        *cached = Some((generation, client.clone()));
        Ok(Lease { client, proxy: None })
    }

    fn report(&self, _: &Lease, _: Outcome) {}
}
