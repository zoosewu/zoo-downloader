//! One task's transfer: probe the server, fetch the missing bytes, finalize the file.
//!
//! Ranged mode (server honours `Range` and reports a size): up to `connections` workers take
//! the missing bytes from the front of the file a block at a time (see `Plan`). Each block
//! retries from where it stopped, so a dropped connection costs only the in-flight bytes.
//!
//! Connections never touch the disk: they hand their bytes to the part file's writer thread
//! (`writer::PartWriter`), which also decides when progress is made durable.
//!
//! Stream mode (no range support or unknown size): one GET from byte 0; a failure restarts it.
//!
//! Cancelling keeps a ranged part file for a later resume; the caller decides whether to
//! discard it.

use crate::cipher::Decrypt;
use crate::connection::{ConnectionSource, Lease, Outcome};
use crate::error::CoreError;
use crate::part_file::{PartFile, Previous, Validator};
use crate::rate::RateLimiter;
use crate::task::ActiveRange;
use crate::writer::PartWriter;
use futures_util::StreamExt;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_RANGE, ETAG, LAST_MODIFIED, RANGE};
use reqwest::{Response, StatusCode};
use std::borrow::Cow;
use std::future::Future;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone)]
pub struct TransferSpec {
    /// The task's own URL. Identifies the resource for resuming, so a part file survives
    /// the direct link changing between resolutions.
    pub origin: String,
    /// What to fetch: the resolved direct link.
    pub url: String,
    /// Sent with every request (from resolution: Referer, Cookie, ...).
    pub headers: Vec<(String, String)>,
    /// Directory and file name of the finished file (renamed on conflict).
    pub dir: PathBuf,
    pub name: String,
    /// In-progress file; see `naming::part_path`.
    pub part_path: PathBuf,
    pub connections: usize,
    /// The least a split of a worker's range leaves on either side (see `run_workers`).
    pub min_split: u64,
    /// The most one request may ask for (sites that refuse large ranges); `None`: a worker's
    /// whole range in one request.
    pub max_request: Option<u64>,
    pub retry: RetryPolicy,
    /// The server's bytes are encrypted: decrypted before they are written (or compared).
    pub decrypt: Option<Decrypt>,
}

impl TransferSpec {
    /// The server's `bytes` at `offset` as the file holds them.
    fn plain<'a>(&self, offset: u64, bytes: &'a [u8]) -> Cow<'a, [u8]> {
        match &self.decrypt {
            None => Cow::Borrowed(bytes),
            Some(decrypt) => {
                let mut plain = bytes.to_vec();
                decrypt.apply(offset, &mut plain);
                Cow::Owned(plain)
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    /// Attempts per segment (and per stream / probe) without progress before giving up.
    pub max_attempts: u32,
    pub base_delay: Duration,
    pub max_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self { max_attempts: 5, base_delay: Duration::from_secs(1), max_delay: Duration::from_secs(30) }
    }
}

impl RetryPolicy {
    /// Delay before retry number `attempt` (1-based): base, 2×base, 4×base, … capped.
    pub fn delay(&self, attempt: u32) -> Duration {
        let factor = 1u32.checked_shl(attempt.saturating_sub(1)).unwrap_or(u32::MAX);
        self.base_delay.saturating_mul(factor).min(self.max_delay)
    }
}

/// Live counters the manager samples for progress and speed, plus the segment picture.
pub struct Progress {
    downloaded: AtomicU64,
    total: AtomicU64,
    /// The part file's writer while a ranged transfer runs; `None` in stream mode or between attempts.
    writer: Mutex<Option<Arc<PartWriter>>>,
    /// Who fetches what while a ranged transfer runs.
    plan: Mutex<Option<Arc<Plan>>>,
}

const UNKNOWN: u64 = u64::MAX;

impl Default for Progress {
    fn default() -> Self {
        Self {
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(UNKNOWN),
            writer: Mutex::new(None),
            plan: Mutex::new(None),
        }
    }
}

impl Progress {
    /// Counters that start where the task left off, so a job that fails before it transfers
    /// anything does not report the task's progress as lost.
    pub fn starting_at(downloaded: u64, total: Option<u64>) -> Self {
        let progress = Self::default();
        progress.reset(downloaded, total);
        progress
    }

    /// Finished and in-flight ranges of a running ranged transfer; `None` in stream mode.
    pub fn segments(&self) -> Option<(Vec<(u64, u64)>, Vec<ActiveRange>)> {
        let done = self.writer.lock().unwrap().as_ref()?.received();
        let active = self.plan.lock().unwrap().as_ref().map(|plan| plan.active()).unwrap_or_default();
        Some((done, active))
    }

    fn set_writer(&self, writer: Option<Arc<PartWriter>>) {
        *self.writer.lock().unwrap() = writer;
        *self.plan.lock().unwrap() = None;
    }

    fn set_plan(&self, plan: Option<Arc<Plan>>) {
        *self.plan.lock().unwrap() = plan;
    }

    pub fn downloaded(&self) -> u64 {
        self.downloaded.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> Option<u64> {
        Some(self.total.load(Ordering::Relaxed)).filter(|&t| t != UNKNOWN)
    }

    fn reset(&self, downloaded: u64, total: Option<u64>) {
        self.downloaded.store(downloaded, Ordering::Relaxed);
        self.total.store(total.unwrap_or(UNKNOWN), Ordering::Relaxed);
    }

    fn add(&self, n: u64) {
        self.downloaded.fetch_add(n, Ordering::Relaxed);
    }
}

/// Everything a transfer shares with the rest of the system.
#[derive(Clone)]
pub struct Ctx {
    pub conn: Arc<dyn ConnectionSource>,
    /// The overall limit, shared by every transfer.
    pub rate: Arc<RateLimiter>,
    /// This download's own limit.
    pub own_rate: Arc<RateLimiter>,
    pub progress: Arc<Progress>,
    pub cancel: CancellationToken,
}

impl Ctx {
    /// Wait until both limits allow `bytes` more.
    async fn throttle(&self, bytes: u64) {
        tokio::join!(self.rate.acquire(bytes), self.own_rate.acquire(bytes));
    }
}

/// Run the transfer to completion. Returns the final file path.
pub async fn run(spec: &TransferSpec, ctx: &Ctx) -> Result<PathBuf, CoreError> {
    let probed = probe_source(spec, ctx).await?;
    fetch(spec, ctx, probed).await
}

/// What the first request learned about the source.
pub struct Probed {
    probe: Probe,
    /// The server's file name (`Content-Disposition`), unsanitized.
    pub filename: Option<String>,
}

/// The first request, retried like any other. The caller may rename the spec before `fetch`.
pub async fn probe_source(spec: &TransferSpec, ctx: &Ctx) -> Result<Probed, CoreError> {
    with_retry(spec.retry, &ctx.cancel, || probe(spec, ctx)).await
}

/// Fetch the missing bytes and finalize the file.
pub async fn fetch(spec: &TransferSpec, ctx: &Ctx, probed: Probed) -> Result<PathBuf, CoreError> {
    let probe = probed.probe;
    let remaining = match &probe {
        Probe::Ranged(v) => v.size.map(|size| size.saturating_sub(ctx.progress.downloaded())),
        Probe::Whole(response) => response.content_length(),
    };
    if let Some(needed) = remaining {
        check_space(&spec.dir, needed)?;
    }
    match probe {
        Probe::Ranged(validator) => match ranged(spec, ctx, validator).await {
            Err(SegmentError::RangeIgnored) => stream(spec, ctx, None).await,
            Err(SegmentError::Core(e)) => Err(e),
            Ok(path) => Ok(path),
        },
        Probe::Whole(response) => {
            // Progress cannot be checked against a server without ranges: the user decides.
            let no_size = Validator { url: spec.origin.clone(), size: None, etag: None, last_modified: None };
            if let Previous::Changed(_) = PartFile::open(spec.part_path.clone(), &no_size)? {
                return Err(no_ranges());
            }
            stream(spec, ctx, Some(response)).await
        }
    }
}

/// Fail early when `needed` more bytes will not fit. The directory may not exist yet: ask
/// about the nearest one that does. If the disk cannot be asked, let the writes find out.
fn check_space(dir: &Path, needed: u64) -> Result<(), CoreError> {
    let Some(existing) = dir.ancestors().find(|d| d.is_dir()) else { return Ok(()) };
    match fs4::available_space(existing) {
        Ok(available) if available < needed => Err(CoreError::InsufficientSpace { needed, available }),
        Ok(_) => Ok(()),
        Err(e) => {
            log::warn!("cannot read free space of {}: {e}", existing.display());
            Ok(())
        }
    }
}

fn no_ranges() -> CoreError {
    CoreError::SourceChanged("the link does not support resuming, so the download so far cannot be checked".into())
}

enum Probe {
    Ranged(Validator),
    /// The server ignored the range; this response already carries the whole body.
    Whole(Response),
}

async fn probe(spec: &TransferSpec, ctx: &Ctx) -> Result<Probed, CoreError> {
    let (lease, response) = send(ctx, spec, Some("bytes=0-0".into())).await?;
    let filename = response.headers().get(CONTENT_DISPOSITION).and_then(|v| crate::naming::from_content_disposition(v.as_bytes()));
    let probe = probe_kind(spec, ctx, lease, response).await?;
    Ok(Probed { probe, filename })
}

async fn probe_kind(spec: &TransferSpec, ctx: &Ctx, lease: Lease, response: Response) -> Result<Probe, CoreError> {
    let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let validator =
        |size| Validator { url: spec.origin.clone(), size, etag: header(ETAG), last_modified: header(LAST_MODIFIED) };

    match response.status() {
        StatusCode::PARTIAL_CONTENT => match header(CONTENT_RANGE).as_deref().and_then(parse_content_range) {
            Some(ContentRange { total: Some(total), .. }) => Ok(Probe::Ranged(validator(Some(total)))),
            // Ranges work but the size is unknown: cannot plan segments.
            _ => Ok(Probe::Whole(send(ctx, spec, None).await?.1)),
        },
        StatusCode::OK => Ok(Probe::Whole(response)),
        StatusCode::RANGE_NOT_SATISFIABLE if header(CONTENT_RANGE).is_some_and(|v| v.ends_with("/0")) => {
            Ok(Probe::Ranged(validator(Some(0))))
        }
        status => {
            ctx.conn.report(&lease, Outcome::Failure);
            Err(CoreError::Http(status.as_u16()))
        }
    }
}

/// Send a GET for the spec's source through the connection source, scoring the lease by
/// time to first byte.
async fn send(ctx: &Ctx, spec: &TransferSpec, range: Option<String>) -> Result<(Lease, Response), CoreError> {
    let lease = ctx.conn.acquire()?;
    let mut request = lease.client.get(&spec.url);
    for (name, value) in &spec.headers {
        request = request.header(name.as_str(), value.as_str());
    }
    if let Some(range) = range {
        request = request.header(RANGE, range);
    }
    let started = Instant::now();
    let sent = tokio::select! {
        _ = ctx.cancel.cancelled() => return Err(CoreError::Cancelled),
        r = request.send() => r,
    };
    match sent {
        Ok(response) => {
            ctx.conn.report(&lease, Outcome::Success { latency: started.elapsed() });
            Ok((lease, response))
        }
        Err(e) => {
            ctx.conn.report(&lease, Outcome::Failure);
            Err(e.into())
        }
    }
}

enum SegmentError {
    /// A ranged request came back as 200: the server stopped honouring ranges.
    RangeIgnored,
    Core(CoreError),
}

impl From<CoreError> for SegmentError {
    fn from(e: CoreError) -> Self {
        SegmentError::Core(e)
    }
}

impl From<std::io::Error> for SegmentError {
    fn from(e: std::io::Error) -> Self {
        SegmentError::Core(e.into())
    }
}

async fn ranged(spec: &TransferSpec, ctx: &Ctx, validator: Validator) -> Result<PathBuf, SegmentError> {
    let path = spec.part_path.clone();
    let part = match blocking(move || PartFile::open(path, &validator).map(|p| (p, validator))).await? {
        (Previous::Same(part), _) => part,
        (Previous::Unverified(part), _) => {
            verify(spec, ctx, &part).await?;
            blocking(move || part.flush().map(|()| part)).await?
        }
        (Previous::Changed(why), _) => return Err(CoreError::SourceChanged(why).into()),
        (Previous::None, validator) => {
            let path = spec.part_path.clone();
            blocking(move || PartFile::create(path, validator)).await?
        }
    };
    ctx.progress.reset(part.downloaded(), part.size());
    let missing = part.missing();
    let writer = Arc::new(PartWriter::start(part)?);
    ctx.progress.set_writer(Some(writer.clone()));
    let result = run_workers(spec, ctx, &writer, missing).await;
    ctx.progress.set_writer(None);
    // Keep whatever was fetched for the next attempt, whether we failed or not.
    let closed = writer.close().await;
    if let Err(e) = result {
        if matches!(e, SegmentError::RangeIgnored) {
            drop(closed);
            let path = spec.part_path.clone();
            blocking(move || PartFile::discard(&path)).await?;
        }
        return Err(e);
    }
    let part = closed?;
    let (dir, name) = (spec.dir.clone(), spec.name.clone());
    Ok(blocking(move || part.finalize(&dir, &name)).await?)
}

/// File system work that may wait on the disk (a sync, a rename), off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(io::Error::other)?
}

const SAMPLES: u64 = 4;
const SAMPLE_LEN: u64 = 64 * 1024;

/// The link is not the one `part` was downloaded from (a new URL, or another server's ETag):
/// sampled ranges of what it holds must come back identical, or the progress is not this file's.
async fn verify(spec: &TransferSpec, ctx: &Ctx, part: &PartFile) -> Result<(), CoreError> {
    for range in samples(&part.done_ranges()) {
        let mut ours = vec![0; (range.end - range.start) as usize];
        part.read_at(range.start, &mut ours)?;
        let theirs = with_retry(spec.retry, &ctx.cancel, || fetch_sample(spec, ctx, range.clone())).await?;
        if *spec.plain(range.start, &theirs) != ours[..] {
            return Err(CoreError::SourceChanged(format!("bytes {}-{} differ", range.start, range.end - 1)));
        }
    }
    Ok(())
}

async fn fetch_sample(spec: &TransferSpec, ctx: &Ctx, range: Range<u64>) -> Result<Vec<u8>, CoreError> {
    let (lease, response) = send(ctx, spec, Some(format!("bytes={}-{}", range.start, range.end - 1))).await?;
    match response.status() {
        StatusCode::PARTIAL_CONTENT => {}
        StatusCode::OK => return Err(no_ranges()),
        status => {
            ctx.conn.report(&lease, Outcome::Failure);
            return Err(CoreError::Http(status.as_u16()));
        }
    }
    let content_range = response.headers().get(CONTENT_RANGE).and_then(|v| v.to_str().ok()).and_then(parse_content_range);
    if !content_range.is_some_and(|cr| cr.start == range.start && cr.end_inclusive == range.end - 1) {
        return Err(CoreError::Protocol(format!("asked for bytes {}-{}, got another range", range.start, range.end - 1)));
    }
    let body = tokio::select! {
        _ = ctx.cancel.cancelled() => return Err(CoreError::Cancelled),
        body = response.bytes() => body?,
    };
    Ok(body.to_vec())
}

/// Up to `SAMPLES` ranges of at most `SAMPLE_LEN` bytes, spread evenly over the done bytes
/// (the first and the last included).
fn samples(done: &[(u64, u64)]) -> Vec<Range<u64>> {
    let covered: u64 = done.iter().map(|(s, e)| e - s).sum();
    let len = SAMPLE_LEN.min(covered);
    let mut out: Vec<Range<u64>> = Vec::new();
    if len == 0 {
        return out;
    }
    for i in 0..SAMPLES {
        // Position `at` counts done bytes only; find the range it falls in.
        let mut at = i * (covered - len) / (SAMPLES - 1);
        for &(s, e) in done {
            if at < e - s {
                let range = s + at..(s + at + len).min(e);
                if out.last() != Some(&range) {
                    out.push(range);
                }
                break;
            }
            at -= e - s;
        }
    }
    out
}

/// Fetch every missing range of the part file with up to `spec.connections` workers.
///
/// Workers take the missing bytes from the front of the file, a block at a time: a hard disk
/// writes near one place instead of `connections` places far apart, and the file fills from its
/// start. A block lasts `BLOCK_SECONDS` of the worker's own speed, so new requests are rare.
/// When nothing is free, a worker takes the second half of what the busiest worker has left,
/// when both halves are still worth a connection. All connections stay busy until the end.
async fn run_workers(spec: &TransferSpec, ctx: &Ctx, writer: &Arc<PartWriter>, missing: Vec<Range<u64>>) -> Result<(), SegmentError> {
    let workers = spec.connections.max(1);
    let plan = Arc::new(Plan::new(missing, workers));
    ctx.progress.set_plan(Some(plan.clone()));

    let mut set = JoinSet::new();
    let spec = Arc::new(spec.clone());
    for id in 0..workers {
        let (plan, writer, ctx, spec) = (plan.clone(), writer.clone(), ctx.clone(), spec.clone());
        set.spawn(async move { worker(id, &spec, &plan, &writer, &ctx).await });
    }
    let mut failure = None;
    while let Some(joined) = set.join_next().await {
        let result = joined.unwrap_or_else(|e| Err(CoreError::Protocol(format!("worker crashed: {e}")).into()));
        if let Err(e) = result {
            set.abort_all();
            failure.get_or_insert(e);
        }
    }
    failure.map_or(Ok(()), Err)
}

/// A worker's range splits only when the other worker keeps at least this many seconds of
/// its own speed: less is over before a new connection gets going.
const SPLIT_SECONDS: f64 = 2.0;

/// A block is this many seconds of the worker's own speed (at least `min_split`).
const BLOCK_SECONDS: f64 = 10.0;

/// Who fetches what. One lock for all of it: a range handed back is always taken by a worker
/// that has not left yet, and a split never races the bytes it moves.
struct Plan(Mutex<PlanState>);

struct PlanState {
    /// Ranges nobody holds, in file order.
    free: Vec<Range<u64>>,
    /// What each worker has left (`start` is the next byte it writes), by worker index.
    slots: Vec<Option<Slot>>,
    /// Each worker's speed over its last range (bytes/s); 0 before it has one.
    speeds: Vec<f64>,
    /// Workers that have not left.
    workers: usize,
}

struct Slot {
    left: Range<u64>,
    fetched: u64,
    since: Instant,
    /// Its last attempt failed; it waits to try again.
    retrying: bool,
}

impl Slot {
    /// The least a split may leave this worker or give away.
    fn floor(&self, min_split: u64) -> u64 {
        // Its first moments say little about its speed.
        let secs = self.since.elapsed().as_secs_f64();
        let speed = if secs >= 1.0 { self.fetched as f64 / secs } else { 0.0 };
        min_split.max((speed * SPLIT_SECONDS) as u64)
    }

    /// Its speed over the range; `None` before its first bytes.
    fn speed(&self) -> Option<f64> {
        let secs = self.since.elapsed().as_secs_f64();
        (self.fetched > 0 && secs > 0.0).then(|| self.fetched as f64 / secs)
    }
}

impl Plan {
    fn new(mut free: Vec<Range<u64>>, workers: usize) -> Self {
        free.sort_by_key(|r| r.start);
        let slots = (0..workers).map(|_| None).collect();
        Plan(Mutex::new(PlanState { free, slots, speeds: vec![0.0; workers], workers }))
    }

    /// The next range for `worker`, and the worker it was split from with what that one keeps.
    /// `None`: nothing worth taking; the worker leaves.
    fn next(&self, worker: usize, min_split: u64) -> Option<(Range<u64>, Option<(usize, Range<u64>)>)> {
        let mut st = self.0.lock().unwrap();
        if let Some(speed) = st.slots[worker].take().and_then(|slot| slot.speed()) {
            st.speeds[worker] = speed;
        }
        let taken = if !st.free.is_empty() {
            // A block from the first free bytes, leaving no sliver too small for a connection.
            // At most a fair share of what is left, so the end needs few splits.
            let fair = st.free.iter().map(|r| r.end - r.start).sum::<u64>() / st.workers.max(1) as u64;
            let block = min_split.max(((st.speeds[worker] * BLOCK_SECONDS) as u64).min(fair)).max(1);
            let first = &mut st.free[0];
            let len = first.end - first.start;
            let take = if len < block.saturating_add(min_split) { len } else { block };
            let range = first.start..first.start + take;
            first.start += take;
            if first.is_empty() {
                st.free.remove(0);
            }
            Some((range, None))
        } else {
            let busiest = (0..st.slots.len())
                .filter_map(|i| st.slots[i].as_ref().map(|s| (i, s.left.end.saturating_sub(s.left.start))))
                .max_by_key(|&(_, left)| left);
            busiest.and_then(|(victim, left)| {
                let slot = st.slots[victim].as_mut()?;
                if left < 2 * slot.floor(min_split) {
                    return None;
                }
                let mid = slot.left.start + left / 2;
                let given = mid..slot.left.end;
                slot.left.end = mid;
                Some((given, Some((victim, slot.left.clone()))))
            })
        };
        match taken {
            Some((range, robbed)) => {
                st.slots[worker] = Some(Slot { left: range.clone(), fetched: 0, since: Instant::now(), retrying: false });
                Some((range, robbed))
            }
            None => {
                st.slots[worker] = None;
                st.workers -= 1;
                None
            }
        }
    }

    /// Each working connection: where it writes next (`start`) and the end of what it has left.
    fn active(&self) -> Vec<ActiveRange> {
        let st = self.0.lock().unwrap();
        st.slots
            .iter()
            .flatten()
            .filter(|s| !s.left.is_empty())
            .map(|s| ActiveRange { start: s.left.start, end: s.left.end, retrying: s.retrying })
            .collect()
    }

    fn set_retrying(&self, worker: usize, retrying: bool) {
        if let Some(slot) = self.0.lock().unwrap().slots[worker].as_mut() {
            slot.retrying = retrying;
        }
    }

    /// What `worker` has left to fetch.
    fn left(&self, worker: usize) -> Range<u64> {
        self.0.lock().unwrap().slots[worker].as_ref().map_or(0..0, |s| s.left.clone())
    }

    /// Claim up to `len` bytes at `offset`, the worker's next byte; fewer (or none) when the
    /// range was split meanwhile.
    fn claim(&self, worker: usize, offset: u64, len: u64) -> u64 {
        let mut st = self.0.lock().unwrap();
        let Some(slot) = st.slots[worker].as_mut() else { return 0 };
        debug_assert_eq!(slot.left.start, offset, "a worker writes where it left off");
        let n = len.min(slot.left.end.saturating_sub(slot.left.start));
        slot.left.start += n;
        slot.fetched += n;
        n
    }

    /// Leave, giving what is left of the range to the remaining workers; false when this is the
    /// last worker (the range would be lost).
    fn hand_back(&self, worker: usize) -> bool {
        let mut st = self.0.lock().unwrap();
        if st.workers <= 1 {
            return false;
        }
        st.workers -= 1;
        if let Some(slot) = st.slots[worker].take() {
            if !slot.left.is_empty() {
                let at = st.free.partition_point(|r| r.start < slot.left.start);
                st.free.insert(at, slot.left);
            }
        }
        true
    }
}

/// A connection the server stopped serving (it stalls, resets, or answers an error) while the
/// others still work: the server limits connections (Baidu Netdisk lets a free account's extra
/// connections stall), so give its range to the others instead of failing the download.
fn connection_refused(e: &CoreError) -> bool {
    matches!(e, CoreError::Http(_) | CoreError::Network(_) | CoreError::NoConnection(_))
}

async fn worker(id: usize, spec: &TransferSpec, plan: &Plan, writer: &PartWriter, ctx: &Ctx) -> Result<(), SegmentError> {
    while plan.next(id, spec.min_split).is_some() {
        let (retry, mut attempt) = (spec.retry, 0);
        loop {
            let left = plan.left(id);
            if left.is_empty() {
                break;
            }
            // Sites that refuse large ranges get several requests per range.
            let request = left.start..spec.max_request.map_or(left.end, |max| left.end.min(left.start + max.max(1)));
            let (result, reached) = fetch_range(spec, request.clone(), writer, ctx, plan, id).await;
            let e = match result {
                Ok(()) => {
                    attempt = 0;
                    continue;
                }
                // Every byte arrived (or the rest was split off) before the connection failed.
                Err(SegmentError::Core(e)) if plan.left(id).is_empty() && e.is_retryable() => break,
                Err(SegmentError::Core(e)) if e.is_retryable() => {
                    // Progress earns a fresh set of attempts; only a stuck range gives up.
                    attempt = if reached > request.start { 1 } else { attempt + 1 };
                    if attempt < retry.max_attempts {
                        plan.set_retrying(id, true);
                        sleep_or_cancel(retry.delay(attempt), &ctx.cancel).await?;
                        plan.set_retrying(id, false);
                        continue;
                    }
                    e
                }
                Err(SegmentError::Core(e)) => e,
                Err(e) => return Err(e),
            };
            if connection_refused(&e) && plan.hand_back(id) {
                return Ok(());
            }
            return Err(e.into());
        }
    }
    Ok(())
}

/// Fetch `range` (where `worker` left off) into the part file, until it ends or the plan gives
/// its rest to another worker. Also returns how far it got.
async fn fetch_range(
    spec: &TransferSpec,
    range: Range<u64>,
    writer: &PartWriter,
    ctx: &Ctx,
    plan: &Plan,
    worker: usize,
) -> (Result<(), SegmentError>, u64) {
    let mut offset = range.start;
    let result = async {
        let (lease, response) = send(ctx, spec, Some(format!("bytes={}-{}", range.start, range.end - 1))).await?;
        match response.status() {
            StatusCode::PARTIAL_CONTENT => {}
            StatusCode::OK => return Err(SegmentError::RangeIgnored),
            status => {
                ctx.conn.report(&lease, Outcome::Failure);
                return Err(CoreError::Http(status.as_u16()).into());
            }
        }
        let content_range = response.headers().get(CONTENT_RANGE).and_then(|v| v.to_str().ok());
        match content_range.and_then(parse_content_range) {
            Some(cr) if cr.start == range.start && cr.end_inclusive == range.end - 1 => {}
            _ => {
                return Err(CoreError::Protocol(format!(
                    "asked for bytes {}-{}, got Content-Range {:?}",
                    range.start,
                    range.end - 1,
                    content_range
                ))
                .into())
            }
        }

        let mut body = response.bytes_stream();
        while offset < range.end {
            let chunk = tokio::select! {
                _ = ctx.cancel.cancelled() => return Err(CoreError::Cancelled.into()),
                next = body.next() => match next {
                    Some(chunk) => chunk.map_err(CoreError::from)?,
                    None => return Err(CoreError::Network("connection closed before segment end".into()).into()),
                },
            };
            let want = chunk.len().min((range.end - offset) as usize) as u64;
            let len = plan.claim(worker, offset, want) as usize;
            if len > 0 {
                ctx.throttle(len as u64).await;
                writer.write(offset, spec.plain(offset, &chunk[..len]).into_owned()).await?;
                offset += len as u64;
                ctx.progress.add(len as u64);
            }
            // The rest went to another worker: drop this response.
            if (len as u64) < want {
                return Ok(());
            }
        }
        Ok(())
    }
    .await;
    (result, offset)
}

/// Whole-body download from byte 0. Any failure restarts it, since the server cannot resume.
async fn stream(spec: &TransferSpec, ctx: &Ctx, mut first: Option<Response>) -> Result<PathBuf, CoreError> {
    let mut attempt = 0;
    loop {
        let result = async {
            let response = match first.take() {
                Some(r) => r,
                None => send(ctx, spec, None).await?.1,
            };
            if response.status() != StatusCode::OK {
                return Err(CoreError::Http(response.status().as_u16()));
            }
            let size = response.content_length();
            let validator = Validator { url: spec.origin.clone(), size, etag: None, last_modified: None };
            let path = spec.part_path.clone();
            let part = blocking(move || PartFile::create(path, validator)).await?;
            ctx.progress.reset(0, size);

            let writer = PartWriter::start(part)?;
            let streamed = stream_body(spec, ctx, response, &writer).await;
            // Closed either way, so a retry can replace the file.
            let closed = writer.close().await;
            let offset = streamed?;
            let part = closed?;
            if size.is_some_and(|s| offset != s) {
                return Err(CoreError::Network(format!("connection closed at {offset} of {size:?} bytes")));
            }
            let (dir, name) = (spec.dir.clone(), spec.name.clone());
            Ok(blocking(move || part.finalize(&dir, &name)).await?)
        }
        .await;

        match result {
            Err(e) if e.is_retryable() && attempt + 1 < spec.retry.max_attempts => {
                attempt += 1;
                sleep_or_cancel(spec.retry.delay(attempt), &ctx.cancel).await?;
            }
            other => return other,
        }
    }
}

/// Hand the whole body to `writer`; returns how many bytes there were.
async fn stream_body(spec: &TransferSpec, ctx: &Ctx, response: Response, writer: &PartWriter) -> Result<u64, CoreError> {
    let mut offset = 0u64;
    let mut body = response.bytes_stream();
    loop {
        let chunk = tokio::select! {
            _ = ctx.cancel.cancelled() => return Err(CoreError::Cancelled),
            next = body.next() => match next {
                Some(chunk) => chunk?,
                None => return Ok(offset),
            },
        };
        ctx.throttle(chunk.len() as u64).await;
        writer.write(offset, spec.plain(offset, &chunk).into_owned()).await?;
        offset += chunk.len() as u64;
        ctx.progress.add(chunk.len() as u64);
    }
}

async fn with_retry<T, F, Fut>(retry: RetryPolicy, cancel: &CancellationToken, mut f: F) -> Result<T, CoreError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, CoreError>>,
{
    let mut attempt = 0;
    loop {
        match f().await {
            Err(e) if e.is_retryable() && attempt + 1 < retry.max_attempts => {
                attempt += 1;
                sleep_or_cancel(retry.delay(attempt), cancel).await?;
            }
            other => return other,
        }
    }
}

async fn sleep_or_cancel(delay: Duration, cancel: &CancellationToken) -> Result<(), CoreError> {
    tokio::select! {
        _ = cancel.cancelled() => Err(CoreError::Cancelled),
        _ = tokio::time::sleep(delay) => Ok(()),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ContentRange {
    start: u64,
    end_inclusive: u64,
    total: Option<u64>,
}

/// Parse `bytes START-END/TOTAL` (TOTAL may be `*`).
fn parse_content_range(value: &str) -> Option<ContentRange> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (span, total) = rest.split_once('/')?;
    let (start, end) = span.split_once('-')?;
    Some(ContentRange {
        start: start.trim().parse().ok()?,
        end_inclusive: end.trim().parse().ok()?,
        total: match total.trim() {
            "*" => None,
            t => Some(t.parse().ok()?),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_range() {
        assert_eq!(
            parse_content_range("bytes 0-0/1234"),
            Some(ContentRange { start: 0, end_inclusive: 0, total: Some(1234) })
        );
        assert_eq!(parse_content_range("bytes 5-9/*").unwrap().total, None);
        assert_eq!(parse_content_range("bytes */0"), None);
        assert_eq!(parse_content_range("items 0-1/2"), None);
    }

    #[test]
    fn samples_spread_over_done_bytes() {
        assert!(samples(&[]).is_empty());
        assert_eq!(samples(&[(10, 20)]), vec![10..20]);
        let mb = 1024 * 1024;
        let s = samples(&[(0, mb), (3 * mb, 4 * mb)]);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0], 0..SAMPLE_LEN);
        assert_eq!(s[3], 4 * mb - SAMPLE_LEN..4 * mb);
        assert!(s.iter().all(|r| r.end <= mb || r.start >= 3 * mb), "samples stay inside done ranges: {s:?}");
    }


    /// As if `worker` had fetched its last range at `speed` bytes/s.
    fn set_speed(plan: &Plan, worker: usize, speed: f64) {
        plan.0.lock().unwrap().speeds[worker] = speed;
    }

    #[test]
    fn blocks_go_out_from_the_front_of_the_file() {
        let plan = Plan::new(vec![0..1000], 4);
        let got: Vec<_> = (0..4).map(|w| plan.next(w, 100).unwrap()).collect();
        assert_eq!(got, vec![(0..100, None), (100..200, None), (200..300, None), (300..400, None)]);
        // The gaps of a resumed file, in file order.
        let plan = Plan::new(vec![500..600, 0..100], 1);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..100);
        assert_eq!(plan.next(0, 100).unwrap().0, 500..600);
        assert_eq!(plan.next(0, 100), None);
    }

    #[test]
    fn a_block_lasts_seconds_of_the_workers_own_speed() {
        let plan = Plan::new(vec![0..10_000], 2);
        set_speed(&plan, 0, 50.0);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..500, "50 bytes/s for 10 s");
        assert_eq!(plan.next(1, 100).unwrap().0, 500..600, "no speed yet: the least block");
        // Never more than a fair share of what is left.
        let plan = Plan::new(vec![0..1000], 2);
        set_speed(&plan, 0, 1e9);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..500);
        // Small files get fewer connections, not slivers.
        let plan = Plan::new(vec![0..150], 2);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..150);
    }

    #[test]
    fn a_free_worker_takes_half_of_the_busiest_range() {
        let plan = Plan::new(vec![0..1000], 1);
        set_speed(&plan, 0, 1000.0);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..1000);
        // Nothing is free; a worker that joins takes the second half of what worker 0 has left.
        add_worker(&plan);
        assert_eq!(plan.next(1, 100), Some((500..1000, Some((0, 0..500)))));
    }

    /// Another worker, as one that finished its own range would be.
    fn add_worker(plan: &Plan) {
        let mut st = plan.0.lock().unwrap();
        st.slots.push(None);
        st.speeds.push(0.0);
        st.workers += 1;
    }

    #[test]
    fn a_split_stops_the_worker_at_its_new_end() {
        let plan = Plan::new(vec![0..1000], 1);
        set_speed(&plan, 0, 1000.0);
        plan.next(0, 100);
        assert_eq!(plan.claim(0, 0, 300), 300);
        add_worker(&plan);
        assert_eq!(plan.next(1, 100).unwrap().0, 650..1000);
        assert_eq!(plan.claim(0, 300, 400), 350, "only up to the new end");
        assert_eq!(plan.claim(0, 650, 10), 0);
        assert!(plan.left(0).is_empty());
    }

    #[test]
    fn ranges_too_small_to_split_are_left_alone() {
        let plan = Plan::new(vec![0..150], 2);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..150);
        assert_eq!(plan.next(1, 100), None, "75 bytes each would be under the floor");
    }

    #[test]
    fn a_range_handed_back_comes_before_later_bytes() {
        let plan = Plan::new(vec![0..1000], 2);
        assert_eq!(plan.next(0, 100).unwrap().0, 0..100);
        assert_eq!(plan.next(1, 100).unwrap().0, 100..200);
        plan.claim(0, 0, 50);
        assert!(plan.hand_back(0));
        assert!(!plan.hand_back(1), "the last worker keeps its range");
        assert_eq!(plan.claim(1, 100, 100), 100);
        assert_eq!(plan.next(1, 100).unwrap().0, 50..100);
        set_speed(&plan, 1, 0.0);
        assert_eq!(plan.next(1, 100).unwrap().0, 200..300);
    }

    #[test]
    fn active_ranges_run_from_where_each_connection_writes() {
        let plan = Plan::new(vec![0..1000], 2);
        plan.next(0, 500);
        plan.next(1, 500);
        plan.claim(1, 500, 120);
        plan.set_retrying(0, true);
        assert_eq!(
            plan.active(),
            vec![
                ActiveRange { start: 0, end: 500, retrying: true },
                ActiveRange { start: 620, end: 1000, retrying: false }
            ]
        );
    }

    #[test]
    fn retry_delay_backs_off_and_caps() {
        let p = RetryPolicy { max_attempts: 9, base_delay: Duration::from_secs(1), max_delay: Duration::from_secs(10) };
        assert_eq!(p.delay(1), Duration::from_secs(1));
        assert_eq!(p.delay(2), Duration::from_secs(2));
        assert_eq!(p.delay(3), Duration::from_secs(4));
        assert_eq!(p.delay(5), Duration::from_secs(10));
        assert_eq!(p.delay(64), Duration::from_secs(10));
    }
}
