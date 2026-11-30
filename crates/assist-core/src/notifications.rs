//! Notifications from the owner's messaging apps (PLAN.md section 7.2): the phone's, from
//! the apps `[notifications] apps` lists, and those a paired phone mirrors to the computer.
//! The newest [`KEEP`] stay for "read my notifications", and each one goes to the
//! proactive rules as it arrives. Their text is data from other people: it is shown and
//! spoken, never matched as a command.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::broadcast;

/// Notifications kept.
pub const KEEP: usize = 50;
/// Longest app name, title and text kept, in characters.
pub const MAX_APP: usize = 64;
/// Longest title kept.
pub const MAX_TITLE: usize = 200;
/// Longest text kept.
pub const MAX_TEXT: usize = 1000;

/// One notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// The app's name, e.g. `WhatsApp`.
    pub app: String,
    /// Usually the sender or chat, e.g. `Priye`.
    pub title: String,
    /// The message.
    pub text: String,
    /// When it came, Unix ms.
    pub at: u64,
}

impl Notification {
    /// A notification with each part trimmed and cut to its bound.
    pub fn new(app: &str, title: &str, text: &str, at: u64) -> Self {
        let cut = |s: &str, max: usize| s.trim().chars().take(max).collect::<String>();
        Self {
            app: cut(app, MAX_APP),
            title: cut(title, MAX_TITLE),
            text: cut(text, MAX_TEXT),
            at,
        }
    }

    /// How it is said: `WhatsApp, Priye: on my way`.
    pub fn line(&self) -> String {
        match (self.title.is_empty(), self.text.is_empty()) {
            (false, false) => format!("{}, {}: {}", self.app, self.title, self.text),
            (false, true) => format!("{}: {}", self.app, self.title),
            (true, _) => format!("{}: {}", self.app, self.text),
        }
    }
}

/// The newest notifications, and a feed of new ones. Cheap to clone; clones share both.
#[derive(Clone)]
pub struct Inbox {
    kept: Arc<Mutex<VecDeque<Notification>>>,
    feed: broadcast::Sender<Notification>,
}

impl Default for Inbox {
    fn default() -> Self {
        Self {
            kept: Arc::default(),
            feed: broadcast::channel(16).0,
        }
    }
}

impl Inbox {
    /// Keeps `notification` (dropping the oldest past [`KEEP`]) and passes it on. One with
    /// neither title nor text is dropped.
    pub fn push(&self, notification: Notification) {
        if notification.title.is_empty() && notification.text.is_empty() {
            return;
        }
        {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.len() == KEEP {
                kept.pop_front();
            }
            kept.push_back(notification.clone());
        }
        // Nobody listening is fine.
        let _ = self.feed.send(notification);
    }

    /// The kept notifications, oldest first.
    pub fn recent(&self) -> Vec<Notification> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.iter().cloned().collect()
    }

    /// New notifications as they arrive.
    pub fn subscribe(&self) -> broadcast::Receiver<Notification> {
        self.feed.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_keeps_the_newest_bounded_notifications() {
        let inbox = Inbox::default();
        for i in 0..KEEP + 5 {
            inbox.push(Notification::new(
                "WhatsApp",
                "Priye",
                &format!("hi {i}"),
                0,
            ));
        }
        let mut feed = inbox.subscribe();
        inbox.push(Notification::new("WhatsApp", " ", "", 0));
        inbox.push(Notification::new("WhatsApp", "Priye", "last", 0));
        let recent = inbox.recent();
        assert_eq!(recent.len(), KEEP);
        assert_eq!(recent[0].text, "hi 6");
        assert_eq!(feed.try_recv().unwrap().line(), "WhatsApp, Priye: last");
        assert!(feed.try_recv().is_err(), "an empty one is dropped");
        let long = Notification::new("A", "B", &"x".repeat(MAX_TEXT + 10), 0);
        assert_eq!(long.text.len(), MAX_TEXT);
        assert_eq!(
            Notification::new("Messages", "", "Your code", 0).line(),
            "Messages: Your code"
        );
    }
}
