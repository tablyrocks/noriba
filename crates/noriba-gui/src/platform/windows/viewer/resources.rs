//! `WebResourceRequested` (spec §5.1 / §7.2): shell files answered at once,
//! document images read on a small worker pool (a UNC image must not stall
//! the UI) and answered through a deferral on the UI thread. Anything else
//! is a 404.
//!
//! Nothing here reads the host through `with_host`: a request can arrive
//! while the host is taken out (a COM call made from `with_host` pumps
//! messages), and it would then get no response at all. The environment
//! is captured by the event handler's closure (released with the handler)
//! and the document folder lives in its own per-window table, which
//! `declare` keeps current.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, PoisonError};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, PWSTR};

use crate::viewer::resource::{PageResource, Served, ServedBytes, classify, serve_shell};

struct Pending {
    hwnd: isize,
    env: ICoreWebView2Environment,
    args: ICoreWebView2WebResourceRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static PENDING: RefCell<HashMap<u64, Pending>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    /// The declared document's folder per window (images are served from
    /// under it only).
    static DOC_DIRS: RefCell<HashMap<isize, PathBuf>> = RefCell::new(HashMap::new());
    /// v0.5.8: the declared PDF per window (`pdf/<version>` is answered from it).
    static PDF_BYTES: RefCell<HashMap<isize, crate::viewer::surface::PdfBytes>> = RefCell::new(HashMap::new());
}

/// The document folder of `hwnd`'s current declaration (`None`: no viewer).
pub(super) fn set_doc_dir(hwnd: HWND, dir: Option<PathBuf>) {
    let k = hwnd.0 as isize;
    DOC_DIRS.with(|m| match dir {
        Some(d) => {
            m.borrow_mut().insert(k, d);
        }
        None => {
            m.borrow_mut().remove(&k);
        }
    });
}

/// Forget every window's document folder (`shutdown_all`).
pub(super) fn clear_doc_dirs() {
    DOC_DIRS.with(|m| m.borrow_mut().clear());
}

/// The declared PDF of `hwnd` (`None`: no PDF shown).
pub(super) fn set_pdf(hwnd: HWND, pdf: Option<crate::viewer::surface::PdfBytes>) {
    let k = hwnd.0 as isize;
    PDF_BYTES.with(|m| match pdf {
        Some(p) => {
            m.borrow_mut().insert(k, p);
        }
        None => {
            m.borrow_mut().remove(&k);
        }
    });
}

/// Forget every window's declared PDF (`shutdown_all`).
pub(super) fn clear_pdf() {
    PDF_BYTES.with(|m| m.borrow_mut().clear());
}

pub(super) fn on_request(
    hwnd: HWND,
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
) {
    let uri = unsafe {
        let Ok(req) = args.Request() else { return };
        let mut p = PWSTR::null();
        if req.Uri(&mut p).is_err() {
            return;
        }
        webview2_com::take_pwstr(p)
    };
    let origin = noriba_viewer::shell::WINDOWS_ORIGIN;
    match classify(&uri, origin) {
        PageResource::Shell(path) => respond(env, args, serve_shell(&path, origin).ok_or(404)),
        PageResource::DocAsset(rel) => {
            let dir = DOC_DIRS.with(|m| m.borrow().get(&(hwnd.0 as isize)).cloned());
            let Some(dir) = dir else {
                return respond(env, args, Err(404));
            };
            let Ok(deferral) = (unsafe { args.GetDeferral() }) else {
                return;
            };
            let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
            let raw = hwnd.0 as isize;
            PENDING.with(|p| {
                p.borrow_mut().insert(
                    id,
                    Pending {
                        hwnd: raw,
                        env: env.clone(),
                        args: args.clone(),
                        deferral,
                    },
                )
            });
            ASSET_POOL.submit(Box::new(move || {
                let result = crate::viewer::resource::load_doc_asset(&dir, &rel);
                super::queue_from_thread(raw, super::ThreadItem::AssetLoaded { id, result });
            }));
        }
        PageResource::PdfBytes(version) => {
            let r = PDF_BYTES.with(|m| {
                crate::viewer::resource::serve_pdf(m.borrow().get(&(hwnd.0 as isize)), version)
            });
            respond(env, args, r);
        }
        PageResource::ImageBytes(version) => {
            let r = PDF_BYTES.with(|m| {
                crate::viewer::resource::serve_image(m.borrow().get(&(hwnd.0 as isize)), version)
            });
            respond(env, args, r);
        }
        PageResource::Unknown => respond(env, args, Err(404)),
    }
}

/// Image reads of every window: a page with many images (or a slow share)
/// queues its reads here instead of starting one thread per image.
static ASSET_POOL: WorkerPool = WorkerPool::new(4);

type Job = Box<dyn FnOnce() + Send + 'static>;

/// A fixed number of worker threads, started on demand and never joined
/// (they wait for work until the process exits). A job never touches the
/// host: it reports through `queue_from_thread`.
pub(super) struct WorkerPool {
    max: usize,
    state: Mutex<PoolState>,
    ready: Condvar,
}

struct PoolState {
    jobs: VecDeque<Job>,
    /// Threads started so far (never more than `max`).
    workers: usize,
    /// Workers waiting for a job.
    idle: usize,
}

impl WorkerPool {
    pub(super) const fn new(max: usize) -> Self {
        Self {
            max,
            state: Mutex::new(PoolState {
                jobs: VecDeque::new(),
                workers: 0,
                idle: 0,
            }),
            ready: Condvar::new(),
        }
    }

    /// Queue `job`; a worker is started only when none is idle and the
    /// pool is below its size.
    pub(super) fn submit(&'static self, job: Job) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.jobs.push_back(job);
        if st.idle == 0 && st.workers < self.max {
            st.workers += 1;
            drop(st);
            std::thread::spawn(move || self.work());
        } else {
            drop(st);
            self.ready.notify_one();
        }
    }

    /// Threads started so far.
    #[cfg(test)]
    fn workers(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .workers
    }

    fn work(&self) {
        loop {
            let job = {
                let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                loop {
                    if let Some(job) = st.jobs.pop_front() {
                        break job;
                    }
                    st.idle += 1;
                    st = self.ready.wait(st).unwrap_or_else(PoisonError::into_inner);
                    st.idle -= 1;
                }
            };
            // A panicking read must not take the worker (and its queue) down.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
        }
    }
}

/// A worker thread's read finished: answer the deferred request.
pub(super) fn complete(id: u64, result: Result<Served, u16>) {
    let Some(p) = PENDING.with(|m| m.borrow_mut().remove(&id)) else {
        return;
    };
    respond(&p.env, &p.args, result);
    unsafe {
        let _ = p.deferral.Complete();
    }
}

/// Release this window's deferred requests (the WebView is closing).
pub(super) fn drop_pending(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    let mine: Vec<Pending> = PENDING.with(|m| {
        let mut m = m.borrow_mut();
        let ids: Vec<u64> = m
            .iter()
            .filter(|(_, p)| p.hwnd == raw)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter().filter_map(|id| m.remove(&id)).collect()
    });
    for p in mine {
        unsafe {
            let _ = p.deferral.Complete();
        }
    }
}

fn respond(
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    r: Result<Served, u16>,
) {
    let (status, reason, headers, bytes) = match r {
        Ok(s) => (200, "OK", format!("Content-Type: {}", s.mime), s.bytes),
        Err(code) => (
            i32::from(code),
            "Refused",
            "Content-Type: text/plain".to_string(),
            ServedBytes::Owned(Vec::new()),
        ),
    };
    unsafe {
        let stream = SHCreateMemStream(Some(bytes.as_slice()));
        match env.CreateWebResourceResponse(
            stream.as_ref(),
            status,
            &HSTRING::from(reason),
            &HSTRING::from(headers),
        ) {
            Ok(resp) => {
                let _ = args.SetResponse(&resp);
            }
            Err(e) => tracing::debug!(error = %e, "viewer: CreateWebResourceResponse failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorkerPool;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// Many image reads at once (a page full of images on a slow share): every
    /// one completes, and no more than the pool's size run or exist at once.
    #[test]
    fn the_image_pool_runs_every_job_on_a_bounded_number_of_threads() {
        static POOL: WorkerPool = WorkerPool::new(4);
        static RUNNING: AtomicUsize = AtomicUsize::new(0);
        static PEAK: AtomicUsize = AtomicUsize::new(0);
        static DONE: AtomicUsize = AtomicUsize::new(0);
        const JOBS: usize = 40;
        for _ in 0..JOBS {
            POOL.submit(Box::new(|| {
                let now = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
                PEAK.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(5));
                RUNNING.fetch_sub(1, Ordering::SeqCst);
                DONE.fetch_add(1, Ordering::SeqCst);
            }));
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        while DONE.load(Ordering::SeqCst) < JOBS {
            assert!(Instant::now() < deadline, "jobs never finished");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(POOL.workers() <= 4, "{} workers", POOL.workers());
        assert!(PEAK.load(Ordering::SeqCst) <= 4);
        assert!(
            PEAK.load(Ordering::SeqCst) >= 2,
            "the jobs never ran in parallel"
        );
    }
}
