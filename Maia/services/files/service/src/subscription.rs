//! The handles of subscriptions and jobs: dropping one, or cancel(), stops the work it stands for,
//! also the part of it on a blocking thread (which looks at the flag between steps).

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

use crate::files_capnp::subscription;

/// A stop signal shared by a local task and its blocking thread
pub struct Cancel {
    flag: AtomicBool,
    notify: Notify,
}

impl Cancel {
    pub fn new() -> Arc<Cancel> {
        Arc::new(Cancel { flag: AtomicBool::new(false), notify: Notify::new() })
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Relaxed);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }

    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

/// What a client keeps; its end cancels
pub struct Handle {
    cancel: Arc<Cancel>,
}

impl Handle {
    pub fn client(cancel: Arc<Cancel>) -> subscription::Client {
        capnp_rpc::new_client(Handle { cancel })
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl subscription::Server for Handle {
    async fn cancel(self: Rc<Self>, _: subscription::CancelParams, _: subscription::CancelResults) -> Result<(), capnp::Error> {
        self.cancel.cancel();
        Ok(())
    }
}
