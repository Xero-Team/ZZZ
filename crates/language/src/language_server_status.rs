//! Fan-out of language server binary status updates to every subscriber.
//!
//! The registry produces a status whenever a language server binary is fetched or
//! fails, and each UI surface that shows server health keeps its own receiver. A
//! sender that is gone is dropped on the next send rather than reported.

use crate::LanguageServerName;
use futures::channel::mpsc;
use language_core::BinaryStatus;
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Clone, Default)]
pub(crate) struct ServerStatusSender {
    txs: Arc<Mutex<Vec<mpsc::UnboundedSender<(LanguageServerName, BinaryStatus)>>>>,
}

impl ServerStatusSender {
    pub(crate) fn subscribe(&self) -> mpsc::UnboundedReceiver<(LanguageServerName, BinaryStatus)> {
        let (tx, rx) = mpsc::unbounded();
        self.txs.lock().push(tx);
        rx
    }

    pub(crate) fn send(&self, name: LanguageServerName, status: BinaryStatus) {
        let mut txs = self.txs.lock();
        txs.retain(|tx| tx.unbounded_send((name.clone(), status.clone())).is_ok());
    }
}
