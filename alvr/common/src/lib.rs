mod average;
mod c_api;
mod connection_result;
pub mod inputs;
mod logging;
mod primitives;
mod version;

use parking_lot::{Condvar, Mutex, RwLockWriteGuard};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

pub use anyhow;
pub use glam;
pub use log;
pub use parking_lot;
pub use semver;
pub use settings_schema;

pub use average::*;
pub use c_api::*;
pub use connection_result::*;
pub use inputs::*;
pub use log::{debug, error, info, warn};
pub use logging::*;
pub use primitives::*;
pub use version::*;

pub const ALVR_NAME: &str = "ALVR";

// Simple wrapper for AtomicBool when using Ordering::Relaxed. Deref cannot be implemented (cannot
// return local reference)
#[derive(Default)]
pub struct RelaxedAtomic(AtomicBool);

impl RelaxedAtomic {
    pub const fn new(initial_value: bool) -> Self {
        Self(AtomicBool::new(initial_value))
    }

    pub fn value(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, value: bool) {
        self.0.store(value, Ordering::Relaxed);
    }
}

#[derive(PartialEq, Eq, Debug)]
pub enum LifecycleState {
    StartingUp,
    Idle,
    Resumed,
    ShuttingDown,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Streaming,
    Disconnecting,
}

/// One-shot notification that is never lost.
///
/// A bare `Condvar` paired with a private mutex (the previous `wait_rwlock` design) loses any
/// notification sent between releasing the RwLock and parking on the condvar. During connection
/// setup all worker threads are blocked on the RwLock and wake up exactly in that window; if the
/// socket is already dead they notify immediately and the waiting pipeline would hang forever,
/// leaving the connection stuck in the `Streaming` state and preventing any reconnection.
#[derive(Default)]
pub struct OneshotNotifier {
    triggered: Mutex<bool>,
    condvar: Condvar,
}

impl OneshotNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn notify(&self) {
        *self.triggered.lock() = true;
        self.condvar.notify_all();
    }

    /// Release the write lock, wait until `notify()` has been called (now or at any point in the
    /// past), then re-acquire the write lock.
    pub fn wait_rwlock<T>(&self, guard: &mut RwLockWriteGuard<'_, T>) {
        RwLockWriteGuard::unlocked(guard, || {
            let mut triggered = self.triggered.lock();
            while !*triggered {
                self.condvar.wait(&mut triggered);
            }
        });
    }
}

/// Release the write lock and wait for a notification on `condvar` or until `timeout` elapses,
/// then re-acquire the write lock. Notifications can be missed, so callers must re-check their
/// condition in a loop; the timeout bounds the delay caused by a missed notification.
pub fn wait_rwlock_for<T>(
    condvar: &Condvar,
    guard: &mut RwLockWriteGuard<'_, T>,
    timeout: std::time::Duration,
) {
    let staging_mutex = Mutex::<()>::new(());
    let mut inner_guard = staging_mutex.lock();
    RwLockWriteGuard::unlocked(guard, move || {
        condvar.wait_for(&mut inner_guard, timeout);
    });
}
