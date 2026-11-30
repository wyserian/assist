//! One client connection (WebSocket, or a paired device over iroh): its own dialog,
//! working directory and job subscriptions.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};
use std::time::Instant;

use assist_core::action::Chunk;
use assist_core::dialog::Dialog;
use assist_core::policy::{Principal, Trust};
use assist_core::scheduler::{JobEvent, JobId, JobState};
use assist_proto::{
    Envelope, Hello, JobBrief, JobUpdate, Kind, Notice, Notification, Ran, Reply, Rpc, RpcResult,
    Stream, Subscribe, Utterance,
};
use axum::extract::ws::{Message, WebSocket};
use std::future::Future;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::{rpc, AppState, Credential};

/// Name this side uses in `from`.
pub(crate) const HUB: &str = "hub";

pub(crate) struct Conn {
    pub(crate) state: AppState,
    pub(crate) id: u64,
    pub(crate) credential: Credential,
    pub(crate) principal: Principal,
    dialog: Dialog,
    peer: String,
    cwd: PathBuf,
    /// All job updates, not only this connection's own jobs.
    subscribed: bool,
    /// Proactive messages.
    notices: bool,
    jobs: HashSet<JobId>,
    /// Recent exchanges with the AI model, for its context.
    history: VecDeque<assist_ai::Turn>,
}

/// Lines of AI conversation kept per client.
const AI_HISTORY: usize = 10;
/// Memory records sent with one AI request.
const AI_MEMORY: usize = 5;
/// Reply lines reworded at most.
const REPHRASED: usize = 3;

/// Whole protocol messages in and out, whatever carries them. `recv` must be cancel-safe:
/// the connection loop waits on it next to other events.
pub(crate) trait Transport: Send {
    /// The next message; `None` once the other side is gone.
    fn recv(&mut self) -> impl Future<Output = Option<String>> + Send;
    /// Sends a message; false if the other side is gone.
    fn send(&mut self, text: String) -> impl Future<Output = bool> + Send;
    /// Says goodbye.
    fn close(&mut self) -> impl Future<Output = ()> + Send;
}

impl Transport for WebSocket {
    async fn recv(&mut self) -> Option<String> {
        loop {
            match WebSocket::recv(self).await {
                Some(Ok(Message::Text(text))) => return Some(text.as_str().to_owned()),
                // Pings are answered by axum; binary frames are not part of the protocol.
                Some(Ok(Message::Binary(_) | Message::Ping(_) | Message::Pong(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
            }
        }
    }

    async fn send(&mut self, text: String) -> bool {
        WebSocket::send(self, Message::Text(text.into()))
            .await
            .is_ok()
    }

    async fn close(&mut self) {
        let _ = WebSocket::send(self, Message::Close(None)).await;
    }
}

/// Serves one client until it leaves or is revoked. `outbox` carries messages the hub sends
/// a paired device unasked (commands to run).
pub(crate) async fn run(
    state: AppState,
    mut transport: impl Transport,
    credential: Credential,
    mut outbox: Option<mpsc::Receiver<Envelope>>,
) {
    let (id, cancel, mut answers) = state.connect(&credential);
    let (source, principal) = match &credential {
        Credential::Token => ("cli".to_owned(), Principal::local("cli")),
        Credential::Session(_) => ("web".to_owned(), Principal::local("web")),
        Credential::Node { name, .. } => {
            let source = format!("node:{name}");
            (source.clone(), Principal::remote(&source))
        }
        Credential::Telegram { user } => {
            let source = format!("telegram:{user}");
            (source.clone(), Principal::remote(&source))
        }
    };
    let mut events = state.services.scheduler.subscribe();
    let mut conn = Conn {
        dialog: Dialog::new(state.services.engine.get(), principal.clone()),
        cwd: state.services.default_cwd.clone(),
        state,
        id,
        credential,
        principal,
        peer: source,
        subscribed: false,
        notices: false,
        jobs: HashSet::new(),
        history: VecDeque::new(),
    };
    let mut notices = conn.state.services.notices.subscribe();
    loop {
        let outgoing = tokio::select! {
            biased;
            () = cancel.cancelled() => break,
            frame = transport.recv() => match frame {
                Some(text) => conn.handle(&text).await,
                None => break,
            },
            event = events.recv() => match event {
                Ok(event) => conn.event(event).into_iter().collect(),
                Err(RecvError::Lagged(_)) => Vec::new(),
                Err(RecvError::Closed) => break,
            },
            notice = notices.recv() => match notice {
                Ok(notice) if conn.notices => {
                    vec![Envelope::new(Kind::Notice, HUB, &conn.peer, notice)]
                }
                Ok(_) | Err(RecvError::Lagged(_)) => Vec::new(),
                Err(RecvError::Closed) => break,
            },
            Some(envelope) = next(&mut outbox) => vec![envelope],
            Some(answer) = answers.recv() => {
                // Answered elsewhere: handled as if this client typed it, so its jobs run
                // in its directory and it follows them.
                let reply = conn.converse(&answer.text, true).await;
                let _ = answer.reply.send(reply.clone());
                vec![Envelope::new(Kind::Reply, HUB, &conn.peer, reply)]
            }
        };
        for envelope in outgoing {
            if !transport.send(envelope.encode()).await {
                conn.state.disconnect(conn.id);
                return;
            }
        }
    }
    transport.close().await;
    conn.state.disconnect(conn.id);
}

impl Conn {
    /// Answers one text frame.
    async fn handle(&mut self, frame: &str) -> Vec<Envelope> {
        let message = match Envelope::decode(frame) {
            Ok(message) => message,
            Err(err) => {
                let error = RpcResult::err("bad_request", err.to_string());
                return vec![Envelope::new(Kind::RpcResult, HUB, &self.peer, error)];
            }
        };
        self.peer = message.from.chars().take(64).collect();
        match message.kind {
            Kind::Hello => match message.body::<Hello>() {
                Ok(hello) => vec![self.hello(&message, hello)],
                Err(err) => vec![bad_request(&message, &err)],
            },
            Kind::Utterance => match message.body::<Utterance>() {
                Ok(utterance) => vec![self.utterance(&message, &utterance).await],
                Err(err) => vec![bad_request(&message, &err)],
            },
            Kind::Subscribe => match message.body::<Subscribe>() {
                Ok(subscribe) => {
                    self.subscribed = subscribe.topics.iter().any(|t| t == "jobs");
                    self.notices = subscribe.topics.iter().any(|t| t == "notices");
                    Vec::new()
                }
                Err(err) => vec![bad_request(&message, &err)],
            },
            Kind::Rpc => match message.body::<Rpc>() {
                Ok(call) => {
                    let result = rpc::call(self, call).await;
                    vec![message.answer(Kind::RpcResult, HUB, result)]
                }
                Err(err) => vec![bad_request(&message, &err)],
            },
            Kind::Ran => {
                if let (Credential::Node { id, .. }, Ok(ran)) =
                    (&self.credential, message.body::<Ran>())
                {
                    if let Some(nodes) = self.state.services.nodes.as_ref() {
                        nodes.devices.finished(id, ran);
                    }
                }
                Vec::new()
            }
            Kind::Notification => {
                if let (Credential::Node { .. }, Ok(notification)) =
                    (&self.credential, message.body::<Notification>())
                {
                    self.mirrored(notification);
                }
                Vec::new()
            }
            // Only the hub sends these, pairing happens before a connection runs, and
            // unknown kinds are ignored.
            Kind::Reply
            | Kind::JobUpdate
            | Kind::Notice
            | Kind::RpcResult
            | Kind::Pair
            | Kind::Paired
            | Kind::Run
            | Kind::Unknown => Vec::new(),
        }
    }

    fn hello(&mut self, message: &Envelope, hello: Hello) -> Envelope {
        self.state.name_client(self.id, &hello.client);
        if let Credential::Node { id, .. } = &self.credential {
            if let (Some(push), Some(nodes)) = (&hello.push, self.state.services.nodes.as_ref()) {
                if nodes.devices.set_push(id, push) {
                    let mut peers = nodes.peers.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Err(err) = peers.set_push(id, push) {
                        println!("Could not save a device's push address: {err}");
                    }
                }
            }
            if !hello.contacts.is_empty() {
                learn_contacts(&self.state.services.engine, hello.contacts);
            }
        }
        if let Some(cwd) = hello.cwd.map(PathBuf::from).filter(|p| p.is_dir()) {
            self.cwd = cwd;
        }
        // Only ever lowers trust; a pending question from the old principal is dropped.
        if hello.voice && self.principal.trust == Trust::Local {
            self.principal = Principal::voice("voice");
            self.dialog = Dialog::new(self.state.services.engine.get(), self.principal.clone());
        }
        let ours = Hello {
            client: "assist-server".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            cwd: None,
            voice: false,
            contacts: Vec::new(),
            push: None,
        };
        message.answer(Kind::Hello, HUB, ours)
    }

    /// A paired phone's notification joins this computer's inbox (see [`announce`]).
    fn mirrored(&self, notification: Notification) {
        self.state
            .services
            .inbox
            .push(assist_core::notifications::Notification::new(
                &notification.app,
                &notification.title,
                &notification.text,
                notification.at,
            ));
    }

    async fn utterance(&mut self, message: &Envelope, utterance: &Utterance) -> Envelope {
        let reply = self
            .converse(&utterance.text, utterance.speaker_verified)
            .await;
        message.answer(Kind::Reply, HUB, reply)
    }

    /// Runs `text` through this client's dialog (and the AI model, when it matched no
    /// command), starts the resulting jobs and publishes the question it now waits on, if
    /// any. `vouched`: see `Dialog::handle_vouched`.
    pub(crate) async fn converse(&mut self, text: &str, vouched: bool) -> Reply {
        let engine = self.state.services.engine.get();
        self.dialog.use_engine(Arc::clone(&engine));
        let reply = self
            .dialog
            .handle_vouched(&self.principal, text, vouched, Instant::now());
        let reply = self.with_ai(&engine, text, reply).await;
        if let Some(missed) = &reply.missed {
            self.state.services.store.record_miss(missed);
        }
        let waiting = self.dialog.is_waiting();
        let question = waiting.then(|| reply.say.last().cloned()).flatten();
        self.state.set_question(self.id, question);
        let scheduler = &self.state.services.scheduler;
        let mut answer = Reply {
            say: reply.say,
            jobs: Vec::new(),
            waiting,
        };
        for pipe in reply.run {
            let run = engine.submission(pipe);
            match scheduler.submit_pipe(run, self.principal.clone(), self.cwd.clone()) {
                Ok(ids) => {
                    for id in ids {
                        self.jobs.insert(id);
                        // The scheduler's title has secrets redacted.
                        let title = scheduler.get(id).map(|job| job.title).unwrap_or_default();
                        answer.jobs.push(JobBrief { id, title });
                    }
                }
                Err(err) => answer.say.push(err.to_string()),
            }
        }
        answer
    }

    /// With an AI model: a sentence no command matched goes to it, and its answer replaces
    /// "sorry" (a proposed command or memory goes back through the dialog, which asks);
    /// plain replies may be reworded in the persona's voice.
    async fn with_ai(
        &mut self,
        engine: &assist_core::dialog::Engine,
        text: &str,
        reply: assist_core::dialog::Reply,
    ) -> assist_core::dialog::Reply {
        let Some(ai) = self.state.services.ai.clone() else {
            return reply;
        };
        let config = engine.config();
        let persona = assist_ai::Persona {
            name: config.persona.name.clone(),
            address: config.persona.address.clone(),
        };
        if reply.missed.is_none() {
            return self
                .reworded(&ai, &persona, reply, config.ai.rephrase)
                .await;
        }
        let memory = if config.ai.memory {
            let (data, query) = (self.state.services.data_dir.clone(), text.to_owned());
            tokio::task::spawn_blocking(move || {
                assist_core::memory::matching(&data, &query)
                    .into_iter()
                    .take(AI_MEMORY)
                    .map(|record| record.sentence())
                    .collect()
            })
            .await
            .unwrap_or_default()
        } else {
            Vec::new()
        };
        self.audit_ai(&ai, memory.len());
        let history: Vec<_> = self.history.iter().cloned().collect();
        let answer = match ai
            .converse(&persona, &engine.ai_menu(), &memory, &history, text)
            .await
        {
            Ok(answer) => answer,
            Err(why) => {
                println!("AI: {why}");
                return reply;
            }
        };
        self.remember_turn(text, &answer.say);
        let proposal = match (&answer.command, &answer.remember) {
            (Some((command, slots)), _) => Some(engine.ai_proposal(command, slots)),
            (None, Some(fact)) => {
                let slots = std::collections::BTreeMap::from([("text".to_owned(), fact.clone())]);
                Some(engine.ai_proposal("remember", &slots))
            }
            (None, None) => None,
        };
        let mut next = match proposal {
            Some(Ok(plan)) => self.dialog.suggest(plan, Instant::now()),
            Some(Err(why)) => {
                println!("AI: {why}");
                self.dialog.clear();
                assist_core::dialog::Reply::default()
            }
            None => {
                self.dialog.clear();
                assist_core::dialog::Reply::default()
            }
        };
        if !answer.say.is_empty() {
            next.say.insert(0, answer.say);
        }
        if next.say.is_empty() {
            return reply;
        }
        next.missed = reply.missed;
        next
    }

    /// `reply` reworded in the persona's voice when `[ai] rephrase` is on; a question is
    /// left as it is, so what the owner confirms is exactly what runs.
    async fn reworded(
        &self,
        ai: &assist_ai::Ai,
        persona: &assist_ai::Persona,
        mut reply: assist_core::dialog::Reply,
        rephrase: bool,
    ) -> assist_core::dialog::Reply {
        if !rephrase || self.dialog.is_waiting() {
            return reply;
        }
        for line in reply.say.iter_mut().take(REPHRASED) {
            *line = ai.rephrase(persona, line).await;
        }
        reply
    }

    fn remember_turn(&mut self, said: &str, answered: &str) {
        for turn in [
            assist_ai::Turn {
                owner: true,
                text: said.to_owned(),
            },
            assist_ai::Turn {
                owner: false,
                text: answered.to_owned(),
            },
        ] {
            if self.history.len() == AI_HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(turn);
        }
    }

    /// A request to a cloud model is audited (PLAN.md section 3.17), without its text.
    fn audit_ai(&self, ai: &assist_ai::Ai, memory: usize) {
        if !ai.is_cloud() {
            return;
        }
        if let Some(audit) = &self.state.services.audit {
            audit.record(assist_core::audit::AuditRecord {
                ts: assist_proto::now_ms(),
                event: "ai_request".to_owned(),
                job: 0,
                command: "ai".to_owned(),
                title: format!("{} with {memory} memory record(s)", ai.host()),
                source: self.principal.source.clone(),
                user: self.principal.user.clone(),
                trust: self.principal.trust.as_str().to_owned(),
                error: None,
            });
        }
    }

    /// The update to send for a scheduler event, if this connection wants it.
    fn event(&mut self, event: JobEvent) -> Option<Envelope> {
        let id = match &event {
            JobEvent::State { id, .. } | JobEvent::Output { id, .. } => *id,
        };
        let own = self.jobs.contains(&id);
        if !own && !self.subscribed {
            return None;
        }
        let update = match event {
            JobEvent::State { id, state } => {
                if state.is_finished() {
                    self.jobs.remove(&id);
                }
                let error = (state == JobState::Failed)
                    .then(|| self.state.services.scheduler.get(id))
                    .flatten()
                    .and_then(|job| job.error)
                    .map(|err| err.message);
                JobUpdate::State { id, state, error }
            }
            JobEvent::Output { id, chunk } => {
                let (stream, text) = match chunk {
                    Chunk::Line(text) => (Stream::Out, text),
                    Chunk::Error(text) => (Stream::Err, text),
                    Chunk::Info(text) => (Stream::Info, text),
                    Chunk::Cwd(path) => {
                        if own {
                            self.cwd = path;
                        }
                        return None;
                    }
                    Chunk::Process(_) => return None,
                };
                JobUpdate::Output { id, stream, text }
            }
        };
        Some(Envelope::new(Kind::JobUpdate, HUB, &self.peer, update))
    }
}

fn bad_request(message: &Envelope, err: &serde_json::Error) -> Envelope {
    message.answer(
        Kind::RpcResult,
        HUB,
        RpcResult::err("bad_request", err.to_string()),
    )
}

/// The next message queued for a device; never resolves for a client without a queue.
async fn next(outbox: &mut Option<mpsc::Receiver<Envelope>>) -> Option<Envelope> {
    match outbox {
        Some(queue) => queue.recv().await,
        None => std::future::pending().await,
    }
}

/// Contact names from elsewhere (a paired phone, the Telegram account) join `[contacts]`, so
/// "text mom" and "telegram priye" match here; numbers, if any, stay where the command runs.
pub fn learn_contacts(live: &assist_core::dialog::LiveEngine, names: Vec<String>) {
    let engine = live.get();
    let mut config = engine.config().clone();
    config.add_found_contacts(names.into_iter().map(|name| (name, String::new())));
    if let Ok(updated) = engine.with_config(Arc::new(config)) {
        live.set(Arc::new(updated));
    }
}

/// Shows and speaks each notification that reaches the inbox (a paired phone's, a Telegram
/// message) on the clients subscribed to notices, outside quiet hours, until `stop`.
pub(crate) async fn announce(state: AppState, stop: tokio_util::sync::CancellationToken) {
    let services = &state.services;
    let mut feed = services.inbox.subscribe();
    loop {
        let notification = tokio::select! {
            () = stop.cancelled() => return,
            next = feed.recv() => match next {
                Ok(notification) => notification,
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            },
        };
        let engine = services.engine.get();
        if !assist_core::proactive::quiet_now(
            &engine.config().proactive,
            &jiff::ZonedDateTime::now(),
        ) {
            let _ = services.notices.send(Notice {
                rule: "notifications".to_owned(),
                text: notification.line(),
            });
        }
    }
}
