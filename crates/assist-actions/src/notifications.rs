//! "read my notifications": the newest notifications from the owner's messaging apps
//! (`assist_core::notifications`), oldest first. Their text comes from other people, so the
//! output is untrusted: a later `send` stage asks, and nothing in it is run.

use std::sync::Arc;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::notifications::Inbox;
use assist_core::policy::Capability;

/// How many are read out.
const SHOWN: usize = 10;

static MANIFEST: Manifest = Manifest {
    name: "read_notifications",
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

/// The action, reading `inbox`.
pub fn action(inbox: Inbox) -> Arc<dyn Action> {
    Arc::new(ReadNotifications(inbox))
}

struct ReadNotifications(Inbox);

impl Action for ReadNotifications {
    fn manifest(&self) -> &Manifest {
        &MANIFEST
    }

    fn run(&self, _ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let recent = self.0.recent();
        Box::pin(async move {
            if recent.is_empty() {
                let _ = out.send(Chunk::Line("No notifications.".to_owned())).await;
                return Ok(());
            }
            for notification in recent.iter().skip(recent.len().saturating_sub(SHOWN)) {
                if out.send(Chunk::Line(notification.line())).await.is_err() {
                    break;
                }
            }
            Ok(())
        })
    }
}
