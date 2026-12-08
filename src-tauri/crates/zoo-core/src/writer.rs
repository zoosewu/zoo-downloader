//! A transfer's disk writes, on a thread of their own.
//!
//! Connections hand their bytes over and go straight back to the network. The thread gathers
//! each connection's bytes into large writes, written in file order (a hard disk seeks less),
//! and records progress every `CHECKPOINT`: everything buffered is written, synced, and only
//! then recorded as done (`PartFile::flush`). Connections wait only when `BUDGET` bytes are
//! still unwritten, which slows the network to the disk.
//!
//! Syncs run on a thread of their own, every `SYNC_BYTES` written. On Windows a sync blocks
//! writes to the file until the disk has everything the cache gathered: 15 s of a fast
//! download took a hard disk 5 s, and the connections stopped. Small syncs keep the disk
//! writing all along and each block short enough for `BUDGET` to cover.

use crate::part_file::{PartFile, RangeSet};
use std::io;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, OwnedSemaphorePermit, Semaphore};

/// Bytes handed over but not yet written, per download; connections wait beyond it.
const BUDGET: usize = 64 * 1024 * 1024;
/// A connection's bytes are written once this many are contiguous.
const WRITE_SIZE: usize = 4 * 1024 * 1024;
/// Everything is written once this much waits, so buffers never hold the whole budget.
const HIGH_WATER: usize = BUDGET / 2;
/// How often progress is recorded: what a crash may cost.
const CHECKPOINT: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(15) };
/// A sync starts once this much was written since the last one.
const SYNC_BYTES: usize = 32 * 1024 * 1024;

enum Msg {
    Data { offset: u64, bytes: Vec<u8>, permit: OwnedSemaphorePermit },
    Close(oneshot::Sender<io::Result<PartFile>>),
}

type Failure = Arc<Mutex<Option<(io::ErrorKind, String)>>>;

pub struct PartWriter {
    tx: Mutex<Option<mpsc::Sender<Msg>>>,
    budget: Arc<Semaphore>,
    size: Option<u64>,
    /// Handed over, written or not: what the connections have fetched.
    received: Mutex<RangeSet>,
    /// The thread's first error; every later write fails with it.
    failed: Failure,
}

impl PartWriter {
    pub fn start(part: PartFile) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let failed = Failure::default();
        let size = part.size();
        let received = Mutex::new(part.done_set());
        let thread_failed = failed.clone();
        std::thread::Builder::new().name("zoo-writer".into()).spawn(move || run(part, rx, thread_failed))?;
        Ok(Self { tx: Mutex::new(Some(tx)), budget: Arc::new(Semaphore::new(BUDGET)), size, received, failed })
    }

    /// Hand `bytes` at `offset` over; waits while the disk is `BUDGET` behind.
    pub async fn write(&self, offset: u64, bytes: Vec<u8>) -> io::Result<()> {
        self.check()?;
        let end = offset + bytes.len() as u64;
        if let Some(size) = self.size.filter(|&size| end > size) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("write past end: {end} > {size}")));
        }
        let permits = bytes.len().min(BUDGET) as u32;
        let permit = self.budget.clone().acquire_many_owned(permits).await.map_err(|_| closed())?;
        let tx = self.tx.lock().unwrap().clone().ok_or_else(closed)?;
        tx.send(Msg::Data { offset, bytes, permit }).map_err(|_| closed())?;
        self.received.lock().unwrap().insert(offset..end);
        Ok(())
    }

    /// Write what is left, checkpoint, and give the part file back. A second call fails.
    pub async fn close(&self) -> io::Result<PartFile> {
        let tx = self.tx.lock().unwrap().take().ok_or_else(closed)?;
        let (reply, done) = oneshot::channel();
        tx.send(Msg::Close(reply)).map_err(|_| closed())?;
        drop(tx);
        done.await.map_err(|_| closed())?
    }

    /// Fetched byte ranges `[start, end)`, sorted; ahead of what is on disk.
    pub fn received(&self) -> Vec<(u64, u64)> {
        self.received.lock().unwrap().ranges().to_vec()
    }

    fn check(&self) -> io::Result<()> {
        match &*self.failed.lock().unwrap() {
            Some((kind, message)) => Err(io::Error::new(*kind, message.clone())),
            None => Ok(()),
        }
    }
}

fn closed() -> io::Error {
    io::Error::other("the part file writer has stopped")
}

/// Bytes waiting to be written: a run of contiguous bytes per connection.
#[derive(Default)]
struct Buffers {
    runs: Vec<Run>,
    buffered: usize,
    /// Written since the last sync started.
    unsynced: usize,
    /// Written since the last record started.
    unrecorded: bool,
}

struct Run {
    start: u64,
    bytes: Vec<u8>,
    /// Released once the bytes are written.
    _permits: Vec<OwnedSemaphorePermit>,
}

impl Buffers {
    fn add(&mut self, part: &PartFile, offset: u64, bytes: Vec<u8>, permit: OwnedSemaphorePermit) -> io::Result<()> {
        self.buffered += bytes.len();
        let i = match self.runs.iter().position(|r| r.start + r.bytes.len() as u64 == offset) {
            Some(i) => {
                let run = &mut self.runs[i];
                run.bytes.extend_from_slice(&bytes);
                run._permits.push(permit);
                i
            }
            None => {
                let mut buf = Vec::with_capacity(WRITE_SIZE.max(bytes.len()));
                buf.extend_from_slice(&bytes);
                self.runs.push(Run { start: offset, bytes: buf, _permits: vec![permit] });
                self.runs.len() - 1
            }
        };
        if self.buffered >= HIGH_WATER {
            self.write_all(part)
        } else if self.runs[i].bytes.len() >= WRITE_SIZE {
            let run = self.runs.swap_remove(i);
            self.write(part, run)
        } else {
            Ok(())
        }
    }

    fn write(&mut self, part: &PartFile, run: Run) -> io::Result<()> {
        self.buffered -= run.bytes.len();
        part.write_at(run.start, &run.bytes)?;
        self.unsynced += run.bytes.len();
        self.unrecorded = true;
        Ok(())
    }

    /// Every run, in file order.
    fn write_all(&mut self, part: &PartFile) -> io::Result<()> {
        let mut runs = std::mem::take(&mut self.runs);
        runs.sort_by_key(|r| r.start);
        for run in runs {
            self.write(part, run)?;
        }
        Ok(())
    }
}

/// The sync in flight, beside the writes.
type Syncing = Option<std::thread::JoinHandle<io::Result<()>>>;

fn joined(sync: std::thread::JoinHandle<io::Result<()>>) -> io::Result<()> {
    sync.join().unwrap_or_else(|_| Err(io::Error::other("syncing the part file panicked")))
}

/// Start a sync when `SYNC_BYTES` were written, or a record (a sync, then the record) when one
/// is due; unless a sync still runs: a later call catches up. `PartFile::flush` records only
/// what was written before its sync.
fn sync_if_due(part: &Arc<PartFile>, buffers: &mut Buffers, syncing: &mut Syncing, last_record: &mut Instant) -> io::Result<()> {
    // Bytes still in a buffer count too: a slow download fills no run for minutes.
    let unrecorded = buffers.unrecorded || !buffers.runs.is_empty();
    let record = unrecorded && last_record.elapsed() >= CHECKPOINT;
    if !record && buffers.unsynced < SYNC_BYTES {
        return Ok(());
    }
    if syncing.as_ref().is_some_and(|s| !s.is_finished()) {
        return Ok(());
    }
    if let Some(sync) = syncing.take() {
        joined(sync)?;
    }
    buffers.unsynced = 0;
    if record {
        buffers.write_all(part)?;
        buffers.unrecorded = false;
        *last_record = Instant::now();
    }
    let part = part.clone();
    let sync = move || if record { part.flush() } else { part.sync() };
    *syncing = Some(std::thread::Builder::new().name("zoo-sync".into()).spawn(sync)?);
    Ok(())
}

/// Write what waits, wait for the sync in flight, then sync and record everything.
fn finish(part: &PartFile, buffers: &mut Buffers, syncing: Syncing) -> io::Result<()> {
    let written = buffers.write_all(part);
    let synced = syncing.map_or(Ok(()), joined);
    // Even after a failure, keep what made it to disk.
    let recorded = part.flush();
    written.and(synced).and(recorded)
}

fn run(part: PartFile, rx: mpsc::Receiver<Msg>, failed: Failure) {
    let part = Arc::new(part);
    let mut buffers = Buffers::default();
    let mut syncing: Syncing = None;
    let mut last_record = Instant::now();
    let fail = |buffers: &mut Buffers, e: io::Error| {
        log::warn!("cannot write {}: {e}", part.path().display());
        // Drop what waits, releasing the connections; they fail on their next write.
        *buffers = Buffers::default();
        failed.lock().unwrap().get_or_insert((e.kind(), e.to_string()));
    };
    let failure = || failed.lock().unwrap().clone().map(|(kind, message)| io::Error::new(kind, message));
    loop {
        // Until a record is due; while a sync runs, a while longer to check on it.
        let wait = CHECKPOINT.saturating_sub(last_record.elapsed()).max(Duration::from_millis(100));
        let message = rx.recv_timeout(wait);
        match message {
            Ok(Msg::Data { offset, bytes, permit }) => {
                if failure().is_none() {
                    if let Err(e) = buffers.add(&part, offset, bytes, permit) {
                        fail(&mut buffers, e);
                    }
                }
            }
            Ok(Msg::Close(reply)) => {
                let finished = finish(&part, &mut buffers, syncing.take());
                let result = match failure() {
                    Some(e) => Err(e),
                    None => finished.and_then(|()| {
                        Arc::try_unwrap(part).map_err(|_| io::Error::other("the part file is still shared"))
                    }),
                };
                let _ = reply.send(result);
                return;
            }
            // Every handle dropped without `close` (an aborted transfer): keep the progress.
            Err(RecvTimeoutError::Disconnected) => {
                if let Err(e) = finish(&part, &mut buffers, syncing.take()) {
                    log::warn!("cannot save the progress of {}: {e}", part.path().display());
                }
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if failure().is_none() {
            if let Err(e) = sync_if_due(&part, &mut buffers, &mut syncing, &mut last_record) {
                fail(&mut buffers, e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_file::Validator;

    fn validator(size: u64) -> Validator {
        Validator { url: "https://x/f".into(), size: Some(size), etag: None, last_modified: None }
    }

    #[tokio::test]
    async fn writes_land_and_are_recorded_on_close() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.part");
        let writer = PartWriter::start(PartFile::create(path.clone(), validator(10)).unwrap()).unwrap();
        writer.write(5, b"56789".to_vec()).await.unwrap();
        writer.write(0, b"01".to_vec()).await.unwrap();
        writer.write(2, b"234".to_vec()).await.unwrap();
        assert_eq!(writer.received(), vec![(0, 10)]);

        let part = writer.close().await.unwrap();
        assert!(part.is_complete());
        assert_eq!(recorded(&path), vec![(0, 10)]);
        let out = part.finalize(dir.path(), "f.bin").unwrap();
        assert_eq!(std::fs::read(out).unwrap(), b"0123456789");
        assert!(writer.close().await.is_err(), "closed once");
    }

    /// The finished ranges on record; none before the first checkpoint.
    fn recorded(path: &std::path::Path) -> Vec<(u64, u64)> {
        PartFile::read_record(path).map_or(vec![], |(_, done)| done)
    }

    /// The record only ever holds checkpointed bytes: handed over is not on disk yet.
    #[tokio::test]
    async fn nothing_is_recorded_before_a_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.part");
        let writer = PartWriter::start(PartFile::create(path.clone(), validator(8)).unwrap()).unwrap();
        writer.write(0, b"abcd".to_vec()).await.unwrap();
        assert_eq!(recorded(&path), vec![]);
        drop(writer); // abandoned without close: the thread still checkpoints
        for _ in 0..100 {
            if recorded(&path) == vec![(0, 4)] {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("an abandoned writer did not save its progress");
    }

    /// Checkpoints come while the download runs, not only at the end.
    #[tokio::test]
    async fn progress_is_recorded_while_writing_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.part");
        let writer = PartWriter::start(PartFile::create(path.clone(), validator(100)).unwrap()).unwrap();
        writer.write(0, vec![1; 10]).await.unwrap();
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if recorded(&path) == vec![(0, 10)] {
                writer.write(10, vec![2; 10]).await.unwrap();
                let part = writer.close().await.unwrap();
                assert_eq!(part.done_ranges(), vec![(0, 20)]);
                assert_eq!(recorded(&path), vec![(0, 20)]);
                return;
            }
        }
        panic!("no checkpoint while the writer was open");
    }

    #[tokio::test]
    async fn writes_past_the_end_are_refused_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let writer = PartWriter::start(PartFile::create(dir.path().join("f.part"), validator(4)).unwrap()).unwrap();
        assert_eq!(writer.write(2, b"abc".to_vec()).await.unwrap_err().kind(), io::ErrorKind::InvalidInput);
        writer.close().await.unwrap();
    }

    /// A disk error fails the next write and the close.
    #[tokio::test]
    async fn a_disk_error_fails_the_transfer() {
        let dir = tempfile::tempdir().unwrap();
        let size = 2 * WRITE_SIZE as u64;
        let part = PartFile::create(dir.path().join("f.part"), validator(size)).unwrap().read_only_for_test();
        let writer = PartWriter::start(part).unwrap();
        // A full run is written at once, and fails.
        writer.write(0, vec![0; WRITE_SIZE]).await.unwrap();
        let mut failed = false;
        for _ in 0..100 {
            if writer.write(WRITE_SIZE as u64, vec![0; 16]).await.is_err() {
                failed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(failed, "the write error never reached the connections");
        assert!(writer.close().await.is_err());
    }

    /// Connections wait while the budget is unwritten, and go on as the disk catches up.
    #[tokio::test]
    async fn connections_wait_while_the_budget_is_unwritten() {
        let dir = tempfile::tempdir().unwrap();
        let writer = PartWriter::start(PartFile::create(dir.path().join("f.part"), validator(8)).unwrap()).unwrap();
        let unwritten = writer.budget.clone().acquire_many_owned(BUDGET as u32).await.unwrap();
        let waiting = tokio::time::timeout(Duration::from_millis(100), writer.write(0, b"abcd".to_vec())).await;
        assert!(waiting.is_err(), "handed over past the budget");
        drop(unwritten);
        writer.write(0, b"abcd".to_vec()).await.unwrap();
        assert_eq!(writer.received(), vec![(0, 4)]);
        writer.close().await.unwrap();
    }

    /// A run is written as soon as it is full, not at the next checkpoint.
    #[tokio::test]
    async fn full_runs_are_written_before_the_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.part");
        let writer = PartWriter::start(PartFile::create(path.clone(), validator(WRITE_SIZE as u64)).unwrap()).unwrap();
        writer.write(0, vec![7; WRITE_SIZE]).await.unwrap();
        for _ in 0..100 {
            let mut byte = [0];
            std::fs::File::open(&path).and_then(|f| {
                use std::io::{Read, Seek};
                let mut f = f;
                f.seek(io::SeekFrom::Start(WRITE_SIZE as u64 - 1))?;
                f.read_exact(&mut byte)
            }).unwrap();
            if byte == [7] {
                writer.close().await.unwrap();
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("a full run waited for the checkpoint");
    }
}
