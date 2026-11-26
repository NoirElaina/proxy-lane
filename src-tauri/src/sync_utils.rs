use std::sync::{Mutex, MutexGuard};

pub(crate) fn resume_after_rollback<T>(
    outcome: std::thread::Result<T>,
    rollback: impl FnOnce() -> Result<(), crate::error::AppError>,
) -> T {
    match outcome {
        Ok(result) => result,
        Err(payload) => {
            let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Err(error) = rollback() {
                    log::error!("Rollback after panic failed: {error}");
                }
            }));
            if let Err(secondary) = cleanup {
                std::mem::forget(secondary);
            }
            std::panic::resume_unwind(payload)
        }
    }
}

pub(crate) trait MutexExt<T: ?Sized> {
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub(crate) fn lock_file_operation(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(|poisoned| {
        let guard = poisoned.into_inner();
        lock.clear_poison();
        log::warn!("Recovered file operation lock after a panic");
        guard
    })
}
