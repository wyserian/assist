//! Telegram as the owner (PLAN.md Phase 6): the daemon logs into the owner's own account
//! with grammers (MTProto, pure Rust) and then sends to their chats ("telegram priye saying
//! hi"), reads unread private chats, and passes new private messages to the notification
//! inbox, where they are announced, read and matched by rules like phone notifications.
//!
//! The login happens in steps the CLI drives over rpc (phone, code, password); the owner
//! types each one. The API id and hash from my.telegram.org are the secrets
//! `telegram_api_id` and `telegram_api_hash`. Messages from other people are data: shown and
//! spoken, never matched as a command.

pub mod session;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::normalize::normalize;
use assist_core::notifications::{Inbox, Notification};
use assist_core::policy::Capability;
use assist_core::secrets::Secrets;
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::peer::Peer;
use grammers_client::sender::{SenderPoolFatHandle, UpdatesConfiguration};
use grammers_client::session::updates::UpdatesLike;
use grammers_client::update::Update;
use grammers_client::{tl, Client, SenderPool, SignInError};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use session::FileSession;

/// The secret with the API id from my.telegram.org.
pub const API_ID: &str = "telegram_api_id";
/// The secret with the API hash.
pub const API_HASH: &str = "telegram_api_hash";
/// Chats looked at for names and unread messages.
const MAX_CHATS: usize = 200;
/// Chats with unread messages read out, and messages per chat.
const UNREAD_CHATS: usize = 10;
const UNREAD_EACH: usize = 3;
/// How often the daemon looks for a login it does not have yet.
const LOGIN_CHECK: Duration = Duration::from_secs(30);

/// Why a Telegram step failed, for the owner.
pub type TgResult<T> = Result<T, String>;

/// What the login needs next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Logged in as this name.
    Done(String),
    /// The account has a password (two-step verification); its hint, if any.
    Password(Option<String>),
}

/// The owner's Telegram account in the daemon. Cheap to clone; clones share it.
#[derive(Clone)]
pub struct Telegram(Arc<Shared>);

struct Shared {
    data: PathBuf,
    secrets: Option<Arc<Secrets>>,
    inbox: Inbox,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The connected, logged-in client.
    client: Option<Client>,
    /// A connection waiting for the login code or password.
    pending: Option<Pending>,
}

struct Pending {
    link: Link,
    login: Option<LoginToken>,
    password: Option<PasswordToken>,
}

/// A connection to Telegram and what it needs to close cleanly.
struct Link {
    client: Client,
    pool: SenderPoolFatHandle,
    session: Arc<FileSession>,
    updates: Option<mpsc::Receiver<UpdatesLike>>,
}

impl Link {
    fn open(data: &Path, api_id: i32) -> TgResult<Self> {
        let session = Arc::new(FileSession::open(data).map_err(|e| e.to_string())?);
        let SenderPool {
            runner,
            handle,
            updates,
        } = SenderPool::new(Arc::clone(&session), api_id);
        tokio::spawn(runner.run());
        Ok(Self {
            client: Client::new(handle.clone()),
            pool: handle,
            session,
            updates: Some(updates),
        })
    }

    fn close(&self) {
        let _ = self.session.save();
        self.pool.quit();
    }
}

impl Telegram {
    /// The account for data directory `data`; new private messages go to `inbox`.
    pub fn new(data: &Path, secrets: Option<Arc<Secrets>>, inbox: Inbox) -> Self {
        Self(Arc::new(Shared {
            data: data.to_owned(),
            secrets,
            inbox,
            state: Mutex::default(),
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn client(&self) -> TgResult<Client> {
        self.lock()
            .client
            .clone()
            .ok_or_else(|| "Telegram is not linked; run assist telegram login".to_owned())
    }

    /// The logged-in name, if any.
    pub async fn status(&self) -> Option<String> {
        let client = self.lock().client.clone()?;
        let me = client.get_me().await.ok()?;
        Some(me.full_name())
    }

    /// Login step 1: stores the API id and hash and asks Telegram to send a code to `phone`.
    pub async fn start_login(&self, api_id: i32, api_hash: &str, phone: &str) -> TgResult<()> {
        let api_hash = api_hash.trim();
        if api_id <= 0 || api_hash.len() != 32 || !api_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("the API id is a number and the API hash 32 hex characters, both from my.telegram.org".to_owned());
        }
        let phone: String = phone
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+')
            .collect();
        if phone.len() < 6 {
            return Err("give the phone number with its country code, e.g. +91...".to_owned());
        }
        if let Some(secrets) = &self.0.secrets {
            let (secrets, hash, id) =
                (Arc::clone(secrets), api_hash.to_owned(), api_id.to_string());
            tokio::task::spawn_blocking(move || {
                secrets.set(API_ID, &id)?;
                secrets.set(API_HASH, &hash)
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        }
        // One connection owns the session file at a time.
        if self.lock().client.is_some() {
            return Err("already logged in; run assist telegram logout first".to_owned());
        }
        if let Some(old) = self.lock().pending.take() {
            old.link.close();
        }
        let link = Link::open(&self.0.data, api_id)?;
        let token = match link.client.request_login_code(&phone, api_hash).await {
            Ok(token) => token,
            Err(err) => {
                link.close();
                return Err(format!("Telegram did not send a code: {err}"));
            }
        };
        self.lock().pending = Some(Pending {
            link,
            login: Some(token),
            password: None,
        });
        Ok(())
    }

    /// Login step 2: the code Telegram sent.
    pub async fn code(&self, code: &str) -> TgResult<Step> {
        let (client, token) = {
            let mut state = self.lock();
            let pending = state
                .pending
                .as_mut()
                .ok_or_else(|| "start with the phone number".to_owned())?;
            let token = pending
                .login
                .take()
                .ok_or_else(|| "the code was already used; start again".to_owned())?;
            (pending.link.client.clone(), token)
        };
        match client.sign_in(&token, code.trim()).await {
            Ok(user) => self.finish(user.full_name()).map(Step::Done),
            Err(SignInError::PasswordRequired(password)) => {
                let hint = password.hint().map(str::to_owned);
                if let Some(pending) = self.lock().pending.as_mut() {
                    pending.password = Some(password);
                }
                Ok(Step::Password(hint))
            }
            Err(SignInError::InvalidCode) => {
                if let Some(pending) = self.lock().pending.as_mut() {
                    pending.login = Some(token);
                }
                Err("that code is wrong; try again".to_owned())
            }
            Err(SignInError::SignUpRequired) => Err(
                "this number has no Telegram account; make one in the Telegram app first"
                    .to_owned(),
            ),
            Err(err) => Err(err.to_string()),
        }
    }

    /// Login step 3: the two-step verification password.
    pub async fn password(&self, password: &str) -> TgResult<String> {
        let (client, token) = {
            let mut state = self.lock();
            let pending = state
                .pending
                .as_mut()
                .ok_or_else(|| "start with the phone number".to_owned())?;
            let token = pending
                .password
                .take()
                .ok_or_else(|| "no password was asked for".to_owned())?;
            (pending.link.client.clone(), token)
        };
        match client.check_password(token, password.trim()).await {
            Ok(user) => self.finish(user.full_name()),
            Err(SignInError::InvalidPassword(again)) => {
                if let Some(pending) = self.lock().pending.as_mut() {
                    pending.password = Some(again);
                }
                Err("that password is wrong; try again".to_owned())
            }
            Err(err) => Err(err.to_string()),
        }
    }

    /// The login worked: saves it; [`Telegram::run`] picks it up.
    fn finish(&self, name: String) -> TgResult<String> {
        if let Some(pending) = self.lock().pending.take() {
            pending.link.close();
        }
        Ok(name)
    }

    /// Logs out of Telegram and deletes the saved login.
    pub async fn logout(&self) -> TgResult<()> {
        let client = self.lock().client.take();
        if let Some(client) = client {
            let _ = client.sign_out().await;
        }
        FileSession::remove(&self.0.data).map_err(|e| e.to_string())
    }

    /// Keeps the account connected until `stop`: waits for a login, then passes new private
    /// messages to the inbox. `names` gets the private chats' names once connected, for the
    /// contacts list ("telegram priye").
    pub async fn run(&self, names: impl Fn(Vec<String>) + Send, stop: CancellationToken) {
        loop {
            if let Err(why) = self.connected(&names, &stop).await {
                println!("Telegram account: {why}");
            }
            self.lock().client = None;
            tokio::select! {
                () = stop.cancelled() => return,
                () = tokio::time::sleep(LOGIN_CHECK) => {}
            }
        }
    }

    async fn connected(
        &self,
        names: &impl Fn(Vec<String>),
        stop: &CancellationToken,
    ) -> TgResult<()> {
        if !FileSession::exists(&self.0.data) || self.lock().pending.is_some() {
            return Ok(());
        }
        let Some(api_id) = self.secret(API_ID).await.and_then(|id| id.parse().ok()) else {
            return Ok(());
        };
        let mut link = Link::open(&self.0.data, api_id)?;
        let result = self.listen(&mut link, names, stop).await;
        link.close();
        result
    }

    async fn listen(
        &self,
        link: &mut Link,
        names: &impl Fn(Vec<String>),
        stop: &CancellationToken,
    ) -> TgResult<()> {
        let client = link.client.clone();
        if !client.is_authorized().await.map_err(|e| e.to_string())? {
            FileSession::remove(&self.0.data).map_err(|e| e.to_string())?;
            return Err("the saved login no longer works; run assist telegram login".to_owned());
        }
        // Listing the chats also caches their peers, which the update stream needs.
        names(
            private_chats(&client)
                .await?
                .into_iter()
                .map(|(name, _)| name)
                .collect(),
        );
        self.lock().client = Some(client.clone());
        println!("Telegram account is on.");
        let updates = link
            .updates
            .take()
            .ok_or_else(|| "no update stream".to_owned())?;
        let mut stream = client
            .stream_updates(updates, UpdatesConfiguration { catch_up: false })
            .await
            .map_err(|e| e.to_string())?;
        loop {
            let update = tokio::select! {
                () = stop.cancelled() => break,
                update = stream.next() => update.map_err(|e| e.to_string())?,
            };
            if let Update::NewMessage(message) = update {
                if let (false, Some(Peer::User(user))) = (message.outgoing(), message.peer()) {
                    if !user.is_bot() && !message.text().is_empty() {
                        self.0.inbox.push(Notification::new(
                            "Telegram",
                            &user.full_name(),
                            message.text(),
                            assist_proto::now_ms(),
                        ));
                    }
                }
            }
        }
        let _ = stream.sync_update_state().await;
        Ok(())
    }

    async fn secret(&self, name: &'static str) -> Option<String> {
        let secrets = self.0.secrets.clone()?;
        tokio::task::spawn_blocking(move || secrets.get(name))
            .await
            .ok()?
            .ok()
            .flatten()
    }

    /// "telegram priye saying hi" and "read my telegram messages".
    pub fn actions(&self) -> Vec<Arc<dyn Action>> {
        vec![
            Arc::new(SendMessage(self.clone())),
            Arc::new(ReadUnread(self.clone())),
        ]
    }
}

/// The private chats with people (no bots, not yourself), newest first: name and dialog.
async fn private_chats(client: &Client) -> TgResult<Vec<(String, grammers_client::peer::Dialog)>> {
    let mut chats = Vec::new();
    let mut dialogs = client.iter_dialogs().limit(MAX_CHATS);
    while let Some(dialog) = dialogs.next().await.map_err(|e| e.to_string())? {
        if let Peer::User(user) = dialog.peer() {
            if !user.is_bot() && !user.is_self() && !user.deleted() {
                chats.push((user.full_name(), dialog));
            }
        }
    }
    Ok(chats)
}

/// The chat whose person is called `name` (as matched, any case and spacing).
async fn chat_named(client: &Client, name: &str) -> TgResult<grammers_client::peer::Dialog> {
    let wanted = normalize(name);
    let mut matches: Vec<_> = private_chats(client)
        .await?
        .into_iter()
        .filter(|(chat, _)| normalize(chat) == wanted)
        .collect();
    match matches.len() {
        1 => Ok(matches.remove(0).1),
        0 => Err(format!("no Telegram chat with {name:?}")),
        _ => Err(format!("several Telegram chats are called {name:?}")),
    }
}

static SEND: Manifest = Manifest {
    name: "send_telegram",
    capabilities: &[Capability::Send],
    owner_defined: false,
    lane: Lane::Interactive,
    pipe: PipeShape::NONE,
};

static READ: Manifest = Manifest {
    name: "read_telegram",
    capabilities: &[Capability::Read],
    owner_defined: false,
    lane: Lane::Interactive,
    pipe: PipeShape {
        input: DataKind::Empty,
        output: DataKind::Lines,
        arg: None,
        untrusted: true,
    },
};

/// Sends a message from the owner's account.
struct SendMessage(Telegram);

impl Action for SendMessage {
    fn manifest(&self) -> &Manifest {
        &SEND
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let account = self.0.clone();
        Box::pin(async move {
            let slot = |name: &str| ctx.plan.slots.get(name).cloned().unwrap_or_default();
            let (contact, text) = (slot("contact"), slot("text"));
            if text.trim().is_empty() {
                return Err(ActionError::new("the message is empty"));
            }
            let client = account.client().map_err(ActionError::new)?;
            let chat = chat_named(&client, &contact)
                .await
                .map_err(ActionError::new)?;
            client
                .send_message(chat.peer_ref(), text.as_str())
                .await
                .map_err(|e| ActionError::new(e.to_string()))?;
            let _ = out.send(Chunk::Info(format!("Sent to {contact}."))).await;
            Ok(())
        })
    }
}

/// Reads unread private chats, without marking them read.
struct ReadUnread(Telegram);

impl Action for ReadUnread {
    fn manifest(&self) -> &Manifest {
        &READ
    }

    fn run(&self, _ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let account = self.0.clone();
        Box::pin(async move {
            let client = account.client().map_err(ActionError::new)?;
            let mut lines = Vec::new();
            let mut chats = 0;
            for (name, chat) in private_chats(&client).await.map_err(ActionError::new)? {
                let unread = match &chat.raw {
                    tl::enums::Dialog::Dialog(dialog) => {
                        usize::try_from(dialog.unread_count).unwrap_or(0)
                    }
                    _ => 0,
                };
                if unread == 0 {
                    continue;
                }
                let mut texts = Vec::new();
                let mut messages = client
                    .iter_messages(chat.peer_ref())
                    .limit(unread.min(UNREAD_EACH));
                while let Some(message) = messages
                    .next()
                    .await
                    .map_err(|e| ActionError::new(e.to_string()))?
                {
                    if !message.outgoing() && !message.text().is_empty() {
                        texts.push(message.text().to_owned());
                    }
                }
                // Newest first from Telegram; read oldest first.
                lines.extend(
                    texts
                        .into_iter()
                        .rev()
                        .map(|text| format!("{name}: {text}")),
                );
                chats += 1;
                if chats == UNREAD_CHATS {
                    break;
                }
            }
            if lines.is_empty() {
                lines.push("No unread Telegram messages.".to_owned());
            }
            for line in lines {
                if out.send(Chunk::Line(line)).await.is_err() {
                    break;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grammers_client::session::Session as _;

    fn account(name: &str) -> (Telegram, PathBuf) {
        let dir = std::env::temp_dir().join(format!("assist-tg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Telegram::new(&dir, None, Inbox::default()), dir)
    }

    #[tokio::test]
    async fn bad_logins_are_refused_before_anything_is_sent() {
        let (telegram, dir) = account("refuse");
        let hash = "0123456789abcdef0123456789abcdef";
        assert!(telegram
            .start_login(0, hash, "+911234567890")
            .await
            .is_err());
        assert!(telegram
            .start_login(12345, "not-a-hash", "+911234567890")
            .await
            .is_err());
        assert!(telegram.start_login(12345, hash, "12").await.is_err());
        assert!(telegram.code("12345").await.is_err(), "no login started");
        assert!(telegram.password("pw").await.is_err());
        assert!(telegram
            .client()
            .err()
            .is_some_and(|why| why.contains("assist telegram login")));
        assert_eq!(telegram.status().await, None);
        assert!(!FileSession::exists(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_session_file_round_trips_and_is_removed() {
        let (_, dir) = account("session");
        let session = FileSession::open(&dir).unwrap();
        session.set_home_dc_id(4).await.unwrap();
        assert!(FileSession::exists(&dir));
        let again = FileSession::open(&dir).unwrap();
        assert_eq!(again.home_dc_id().unwrap(), 4);
        assert!(
            again.dc_option(4).unwrap().is_some(),
            "known data centres are kept"
        );
        FileSession::remove(&dir).unwrap();
        FileSession::remove(&dir).unwrap();
        assert!(!FileSession::exists(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
