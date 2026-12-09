//! Test-only stubs and helpers for acp_thread.
//!
//! This module is gated by the `test-support` feature and is not included
//! in production builds. It provides:
//! - `StubAgentConnection` for mocking agent connections in tests
//! - `create_test_png_base64` for generating test images

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use action_log::ActionLog;
use collections::HashMap;
use futures::{channel::oneshot, future::try_join_all};
use gpui::{AppContext as _, WeakEntity};
use parking_lot::Mutex;

use super::*;

/// Creates a PNG image encoded as base64 for testing.
///
/// Generates a solid-color PNG of the specified dimensions and returns
/// it as a base64-encoded string suitable for use in `ImageContent`.
pub fn create_test_png_base64(width: u32, height: u32, color: [u8; 4]) -> String {
    use image::ImageEncoder as _;

    let mut png_data = Vec::new();
    {
        let encoder = image::codecs::png::PngEncoder::new(&mut png_data);
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&color);
        }
        encoder
            .write_image(&pixels, width, height, image::ExtendedColorType::Rgba8)
            .expect("Failed to encode PNG");
    }

    use image::EncodableLayout as _;
    base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        png_data.as_bytes(),
    )
}

/// Test-scoped counter for generating unique session IDs across all
/// `StubAgentConnection` instances within a test case. Set as a GPUI
/// global in test init so each case starts fresh.
pub struct StubSessionCounter(pub AtomicUsize);
impl gpui::Global for StubSessionCounter {}

impl StubSessionCounter {
    pub fn next(cx: &App) -> usize {
        cx.try_global::<Self>().map_or_else(
            || {
                static FALLBACK: AtomicUsize = AtomicUsize::new(0);
                FALLBACK.fetch_add(1, Ordering::SeqCst)
            },
            |g| g.0.fetch_add(1, Ordering::SeqCst),
        )
    }
}

#[derive(Clone)]
pub struct StubAgentConnection {
    sessions: Arc<Mutex<HashMap<acp::SessionId, Session>>>,
    permission_requests: HashMap<acp::ToolCallId, PermissionOptions>,
    next_prompt_updates: Arc<Mutex<Vec<acp::SessionUpdate>>>,
    next_prompt_response: Arc<Mutex<Option<oneshot::Receiver<Result<acp::PromptResponse>>>>>,
    supports_load_session: bool,
    supports_session_additional_directories: bool,
    supports_steering: bool,
    steer_count: Arc<AtomicUsize>,
    agent_id: AgentId,
    telemetry_id: SharedString,
}

struct Session {
    thread: WeakEntity<AcpThread>,
    response_tx: Option<oneshot::Sender<acp::StopReason>>,
}

impl Default for StubAgentConnection {
    fn default() -> Self {
        Self::new()
    }
}

impl StubAgentConnection {
    pub fn new() -> Self {
        Self {
            next_prompt_updates: Default::default(),
            next_prompt_response: Default::default(),
            permission_requests: HashMap::default(),
            sessions: Arc::default(),
            supports_load_session: false,
            supports_session_additional_directories: false,
            supports_steering: false,
            steer_count: Arc::default(),
            agent_id: AgentId::new("stub"),
            telemetry_id: "stub".into(),
        }
    }

    pub fn set_next_prompt_updates(&self, updates: Vec<acp::SessionUpdate>) {
        *self.next_prompt_updates.lock() = updates;
    }

    pub fn defer_next_prompt_response(&self) -> oneshot::Sender<Result<acp::PromptResponse>> {
        let (sender, receiver) = oneshot::channel();
        assert!(self.next_prompt_response.lock().replace(receiver).is_none());
        sender
    }

    pub fn with_permission_requests(
        mut self,
        permission_requests: HashMap<acp::ToolCallId, PermissionOptions>,
    ) -> Self {
        self.permission_requests = permission_requests;
        self
    }

    pub fn with_supports_load_session(mut self, supports_load_session: bool) -> Self {
        self.supports_load_session = supports_load_session;
        self
    }

    pub fn with_supports_session_additional_directories(
        mut self,
        supports_session_additional_directories: bool,
    ) -> Self {
        self.supports_session_additional_directories = supports_session_additional_directories;
        self
    }

    pub fn with_agent_id(mut self, agent_id: AgentId) -> Self {
        self.agent_id = agent_id;
        self
    }

    /// Advertises the steering extension, so a mid-turn prompt can join the
    /// running turn. Steered prompts are counted rather than delivered.
    pub fn with_supports_steering(mut self) -> Self {
        self.supports_steering = true;
        self
    }

    pub fn steer_count(&self) -> usize {
        self.steer_count.load(Ordering::SeqCst)
    }

    pub fn with_telemetry_id(mut self, telemetry_id: SharedString) -> Self {
        self.telemetry_id = telemetry_id;
        self
    }

    fn create_session(
        self: Rc<Self>,
        session_id: acp::SessionId,
        project: Entity<Project>,
        work_dirs: PathList,
        title: Option<SharedString>,
        cx: &mut gpui::App,
    ) -> Entity<AcpThread> {
        let action_log = cx.new(|_| ActionLog::new(project.clone()));
        let thread = cx.new(|cx| {
            AcpThread::new(
                None,
                title,
                Some(work_dirs),
                self.clone(),
                project,
                action_log,
                session_id.clone(),
                watch::Receiver::constant(
                    acp::PromptCapabilities::new()
                        .image(true)
                        .audio(true)
                        .embedded_context(true),
                ),
                cx,
            )
        });
        self.sessions.lock().insert(
            session_id,
            Session {
                thread: thread.downgrade(),
                response_tx: None,
            },
        );
        thread
    }

    pub fn send_update(
        &self,
        session_id: acp::SessionId,
        update: acp::SessionUpdate,
        cx: &mut App,
    ) {
        assert!(
            self.next_prompt_updates.lock().is_empty(),
            "Use either send_update or set_next_prompt_updates"
        );

        self.sessions
            .lock()
            .get(&session_id)
            .expect("entry should be present")
            .thread
            .update(cx, |thread, cx| {
                thread
                    .handle_session_update(update, cx)
                    .expect("handle_session_update should be present");
            })
            .expect("value should be present");
    }

    pub fn end_turn(&self, session_id: acp::SessionId, stop_reason: acp::StopReason) {
        self.sessions
            .lock()
            .get_mut(&session_id)
            .expect("entry should be present")
            .response_tx
            .take()
            .expect("No pending turn")
            .send(stop_reason)
            .expect("channel receiver should be alive");
    }
}

impl AgentConnection for StubAgentConnection {
    fn agent_id(&self) -> AgentId {
        self.agent_id.clone()
    }

    fn telemetry_id(&self) -> SharedString {
        self.telemetry_id.clone()
    }

    fn auth_methods(&self) -> &[acp::AuthMethod] {
        &[]
    }

    fn model_selector(&self, _session_id: &acp::SessionId) -> Option<Rc<dyn AgentModelSelector>> {
        Some(self.model_selector_impl())
    }

    fn new_session(
        self: Rc<Self>,
        project: Entity<Project>,
        work_dirs: PathList,
        cx: &mut gpui::App,
    ) -> Task<gpui::Result<Entity<AcpThread>>> {
        let session_id = acp::SessionId::new(StubSessionCounter::next(cx).to_string());
        let thread = self.create_session(session_id, project, work_dirs, None, cx);
        Task::ready(Ok(thread))
    }

    fn supports_load_session(&self) -> bool {
        self.supports_load_session
    }

    fn supports_session_additional_directories(&self) -> bool {
        self.supports_session_additional_directories
    }

    fn steering(&self, _session_id: &acp::SessionId, _cx: &App) -> Option<Rc<dyn AgentSteering>> {
        self.supports_steering.then(|| {
            Rc::new(StubSteering {
                steer_count: self.steer_count.clone(),
            }) as Rc<dyn AgentSteering>
        })
    }

    fn load_session(
        self: Rc<Self>,
        session_id: acp::SessionId,
        project: Entity<Project>,
        work_dirs: PathList,
        title: Option<SharedString>,
        cx: &mut App,
    ) -> Task<Result<Entity<AcpThread>>> {
        if !self.supports_load_session {
            return Task::ready(Err(anyhow::Error::msg("Loading sessions is not supported")));
        }

        let thread = self.create_session(session_id, project, work_dirs, title, cx);
        Task::ready(Ok(thread))
    }

    fn authenticate(&self, _method_id: acp::AuthMethodId, _cx: &mut App) -> Task<gpui::Result<()>> {
        unimplemented!()
    }

    fn prompt(
        &self,
        _id: UserMessageId,
        params: acp::PromptRequest,
        cx: &mut App,
    ) -> Task<gpui::Result<acp::PromptResponse>> {
        let mut sessions = self.sessions.lock();
        let Session {
            thread,
            response_tx,
        } = sessions
            .get_mut(&params.session_id)
            .expect("entry should be present");
        let mut tasks = vec![];
        if let Some(receiver) = self.next_prompt_response.lock().take() {
            cx.spawn(async move |_| receiver.await?)
        } else if self.next_prompt_updates.lock().is_empty() {
            let (tx, rx) = oneshot::channel();
            response_tx.replace(tx);
            cx.spawn(async move |_| {
                let stop_reason = rx.await?;
                Ok(acp::PromptResponse::new(stop_reason))
            })
        } else {
            for update in self.next_prompt_updates.lock().drain(..) {
                let thread = thread.clone();
                let update = update;
                let permission_request = if let acp::SessionUpdate::ToolCall(tool_call) = &update
                    && let Some(options) = self.permission_requests.get(&tool_call.tool_call_id)
                {
                    Some((tool_call.clone(), options.clone()))
                } else {
                    None
                };
                let task = cx.spawn(async move |cx| {
                    if let Some((tool_call, options)) = permission_request {
                        thread
                            .update(cx, |thread, cx| {
                                thread.request_tool_call_authorization(
                                    tool_call.clone().into(),
                                    options.clone(),
                                    cx,
                                )
                            })??
                            .await;
                    }
                    thread.update(cx, |thread, cx| {
                        thread
                            .handle_session_update(update.clone(), cx)
                            .expect("value should be present");
                    })?;
                    anyhow::Ok(())
                });
                tasks.push(task);
            }

            cx.spawn(async move |_| {
                try_join_all(tasks).await?;
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            })
        }
    }

    fn cancel(&self, session_id: &acp::SessionId, _cx: &mut App) {
        if let Some(end_turn_tx) = self
            .sessions
            .lock()
            .get_mut(session_id)
            .expect("entry should be present")
            .response_tx
            .take()
        {
            end_turn_tx
                .send(acp::StopReason::Cancelled)
                .expect("channel receiver should be alive");
        }
    }

    fn set_title(
        &self,
        _session_id: &acp::SessionId,
        _cx: &App,
    ) -> Option<Rc<dyn AgentSessionSetTitle>> {
        Some(Rc::new(StubAgentSessionSetTitle))
    }

    fn truncate(
        &self,
        _session_id: &acp::SessionId,
        _cx: &App,
    ) -> Option<Rc<dyn AgentSessionTruncate>> {
        Some(Rc::new(StubAgentSessionEditor))
    }

    fn into_any(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

struct StubSteering {
    steer_count: Arc<AtomicUsize>,
}

impl AgentSteering for StubSteering {
    fn steer(
        &self,
        _session_id: &acp::SessionId,
        _content: Vec<acp::ContentBlock>,
        _cx: &mut App,
    ) -> Task<Result<SteerOutcome>> {
        self.steer_count.fetch_add(1, Ordering::SeqCst);
        Task::ready(Ok(SteerOutcome::Injected))
    }
}

struct StubAgentSessionSetTitle;

impl AgentSessionSetTitle for StubAgentSessionSetTitle {
    fn run(&self, _title: SharedString, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }
}

struct StubAgentSessionEditor;

impl AgentSessionTruncate for StubAgentSessionEditor {
    fn run(&self, _: UserMessageId, _: &mut App) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }
}

#[derive(Clone)]
struct StubModelSelector {
    selected_model: Arc<Mutex<AgentModelInfo>>,
}

impl StubModelSelector {
    fn new() -> Self {
        Self {
            selected_model: Arc::new(Mutex::new(AgentModelInfo {
                id: AgentModelId::new("visual-test-model"),
                name: "Visual Test Model".into(),
                description: Some("A stub model for visual testing".into()),
                icon: Some(AgentModelIcon::Named(IconName::ZZZAssistant)),
                is_latest: false,
                cost: None,
            })),
        }
    }
}

impl AgentModelSelector for StubModelSelector {
    fn list_models(&self, _cx: &mut App) -> Task<Result<AgentModelList>> {
        let model = self.selected_model.lock().clone();
        Task::ready(Ok(AgentModelList::Flat(vec![model])))
    }

    fn select_model(&self, model_id: AgentModelId, _cx: &mut App) -> Task<Result<()>> {
        self.selected_model.lock().id = model_id;
        Task::ready(Ok(()))
    }

    fn selected_model(&self, _cx: &mut App) -> Task<Result<AgentModelInfo>> {
        Task::ready(Ok(self.selected_model.lock().clone()))
    }
}

impl StubAgentConnection {
    /// Returns a model selector for this stub connection.
    pub fn model_selector_impl(&self) -> Rc<dyn AgentModelSelector> {
        Rc::new(StubModelSelector::new())
    }
}
