//! Tests for client.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;
use crate::transport::Transport;
use futures::{Stream, channel::mpsc};
use gpui::TestAppContext;
use std::pin::Pin;

struct RecordingSilentTransport {
    sent_tx: mpsc::UnboundedSender<String>,
}

#[async_trait::async_trait]
impl Transport for RecordingSilentTransport {
    async fn send(&self, message: String) -> Result<()> {
        self.sent_tx.unbounded_send(message)?;
        Ok(())
    }

    fn receive(&self) -> Pin<Box<dyn Stream<Item = String> + Send>> {
        Box::pin(futures::stream::pending())
    }

    fn receive_err(&self) -> Pin<Box<dyn Stream<Item = String> + Send>> {
        Box::pin(futures::stream::empty())
    }
}

#[gpui::test]
async fn test_request_timeout_sends_cancelled_notification(cx: &mut TestAppContext) {
    let (sent_tx, mut sent_rx) = mpsc::unbounded();
    let client = Arc::new(
        Client::new(
            ContextServerId("test-timeout".into()),
            "test-timeout".into(),
            Arc::new(RecordingSilentTransport { sent_tx }),
            Some(Duration::from_millis(50)),
            cx.to_async(),
        )
        .unwrap(),
    );

    let request_task = cx.background_spawn({
        let client = Arc::clone(&client);
        async move {
            client
                .request::<serde_json::Value>(
                    "tools/call",
                    serde_json::json!({ "name": "slow_task" }),
                )
                .await
        }
    });

    cx.executor().advance_clock(Duration::from_millis(100));
    let err = request_task.await.expect_err("timed-out request must fail");
    assert!(
        err.to_string().contains("Context server request timeout"),
        "unexpected error: {err}"
    );

    cx.executor().run_until_parked();

    let first_raw = sent_rx.try_recv().expect("outbound request sent");
    let first_msg: serde_json::Value = serde_json::from_str(&first_raw).unwrap();
    let req_id = first_msg["id"].clone();
    assert_eq!(first_msg["method"], "tools/call");

    let cancel_raw = sent_rx
        .try_recv()
        .expect("notifications/cancelled sent on timeout");
    let cancel_msg: serde_json::Value = serde_json::from_str(&cancel_raw).unwrap();
    assert_eq!(cancel_msg["method"], "notifications/cancelled");
    assert_eq!(cancel_msg["params"]["requestId"], req_id);
    assert!(
        cancel_msg["params"]["reason"]
            .as_str()
            .is_some_and(|r| r.contains("timed out")),
        "expected timeout reason, got: {cancel_msg}"
    );
    assert!(
        client.response_handlers.lock().as_ref().unwrap().is_empty(),
        "timed-out request handler should be removed"
    );
}

#[gpui::test]
async fn test_initialize_timeout_does_not_send_cancelled_notification(cx: &mut TestAppContext) {
    let (sent_tx, mut sent_rx) = mpsc::unbounded();
    let client = Arc::new(
        Client::new(
            ContextServerId("test-init-timeout".into()),
            "test-init-timeout".into(),
            Arc::new(RecordingSilentTransport { sent_tx }),
            Some(Duration::from_millis(50)),
            cx.to_async(),
        )
        .unwrap(),
    );

    let request_task = cx.background_spawn({
        let client = Arc::clone(&client);
        async move {
            client
                .request::<crate::types::InitializeResponse>(
                    Initialize::METHOD,
                    crate::types::InitializeParams {
                        protocol_version: crate::types::ProtocolVersion(
                            crate::types::LATEST_PROTOCOL_VERSION.to_string(),
                        ),
                        capabilities: crate::types::ClientCapabilities {
                            experimental: None,
                            sampling: None,
                            roots: None,
                        },
                        meta: None,
                        client_info: crate::types::Implementation {
                            name: "Zed".into(),
                            title: None,
                            version: "1.0.0".into(),
                            description: None,
                        },
                    },
                )
                .await
        }
    });

    cx.executor().advance_clock(Duration::from_millis(100));
    let err = match request_task.await {
        Ok(_) => panic!("timed-out initialize handshake must fail"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("Context server request timeout"),
        "unexpected error: {err}"
    );

    cx.executor().run_until_parked();

    let first_raw = sent_rx
        .try_recv()
        .expect("outbound initialize request sent");
    let first_msg: serde_json::Value = serde_json::from_str(&first_raw).unwrap();
    assert_eq!(first_msg["method"], Initialize::METHOD);

    assert!(
        sent_rx.try_recv().is_err(),
        "initialize timeout must not send notifications/cancelled"
    );
    assert!(
        client.response_handlers.lock().as_ref().unwrap().is_empty(),
        "timed-out initialize handler should be removed"
    );
    drop(client);

    // Also exercise the full ModelContextProtocol::initialize path (which drops Client on err).
    let (sent_tx, mut sent_rx) = mpsc::unbounded();
    let protocol = crate::protocol::ModelContextProtocol::new(
        Client::new(
            ContextServerId("test-protocol-init-timeout".into()),
            "test-protocol-init-timeout".into(),
            Arc::new(RecordingSilentTransport { sent_tx }),
            Some(Duration::from_millis(50)),
            cx.to_async(),
        )
        .unwrap(),
    );
    let init_task = cx.background_spawn(async move {
        protocol
            .initialize(crate::types::Implementation {
                name: "Zed".into(),
                title: None,
                version: "1.0.0".into(),
                description: None,
            })
            .await
    });

    cx.executor().advance_clock(Duration::from_millis(100));
    let err = match init_task.await {
        Ok(_) => panic!("timed-out protocol initialize must fail"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("Context server request timeout"),
        "unexpected error: {err}"
    );

    cx.executor().run_until_parked();

    let first_raw = sent_rx
        .try_recv()
        .expect("outbound protocol initialize request sent");
    let first_msg: serde_json::Value = serde_json::from_str(&first_raw).unwrap();
    assert_eq!(first_msg["method"], Initialize::METHOD);
    assert!(
        sent_rx.try_recv().is_err(),
        "ModelContextProtocol::initialize timeout must not send notifications/cancelled"
    );
}
