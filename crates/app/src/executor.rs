//! The runtime the window runs its background work on. A plain `tokio` runtime, when dropped,
//! waits for every blocking job: after the close button the window stayed on the screen until the
//! search for containers or the check for updates had ended. This one leaves such jobs behind and
//! waits only for those that must not be cut off (see [`must_finish`]).

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static UNFINISHED: AtomicUsize = AtomicUsize::new(0);

/// Held by a job that writes something which would be left half done; closing waits for it.
pub struct MustFinish(());

pub fn must_finish() -> MustFinish {
    UNFINISHED.fetch_add(1, Ordering::SeqCst);
    MustFinish(())
}

impl Drop for MustFinish {
    fn drop(&mut self) {
        UNFINISHED.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct Executor(Option<tokio::runtime::Runtime>);

impl Executor {
    #[allow(clippy::expect_used)] // empty only inside `drop`
    fn runtime(&self) -> &tokio::runtime::Runtime {
        self.0.as_ref().expect("taken only when dropped")
    }
}

impl iced::Executor for Executor {
    fn new() -> Result<Self, std::io::Error> {
        tokio::runtime::Runtime::new().map(|r| Self(Some(r)))
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        drop(self.runtime().spawn(future));
    }

    fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.runtime().enter();
        f()
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime().block_on(future)
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        while UNFINISHED.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Executor as _;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc;
    use std::time::Instant;

    // One test: the counter is shared by the whole program.
    #[test]
    fn closing_leaves_slow_jobs_behind_but_waits_for_writes() {
        let executor = Executor::new().expect("runtime");
        let (started, running) = mpsc::channel();
        executor.enter(|| {
            tokio::task::spawn_blocking(move || {
                started.send(()).expect("test waits");
                std::thread::sleep(Duration::from_secs(20));
            })
        });
        running.recv().expect("job started");
        let start = Instant::now();
        drop(executor);
        assert!(start.elapsed() < Duration::from_secs(5));

        let executor = Executor::new().expect("runtime");
        let written = Arc::new(AtomicBool::new(false));
        let (guard, flag) = (must_finish(), Arc::clone(&written));
        executor.enter(|| {
            tokio::task::spawn_blocking(move || {
                let _guard = guard;
                std::thread::sleep(Duration::from_millis(200));
                flag.store(true, Ordering::SeqCst);
            })
        });
        drop(executor);
        assert!(written.load(Ordering::SeqCst));
    }
}
