use laravel::model::create;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::AddParticipant;
use crate::config::MessagesConfig;
use crate::data::{NewParticipant, NewThread};
use crate::enums::ParticipantRole;
use crate::error::MessagesError;
use crate::events::ThreadCreated;
use crate::models::Thread;
use crate::support::{broadcasts, committed, context, keys, time};

/// Starts a thread with its participants (the PHP `StartThread`): the first owns a group thread,
/// the rest are members; a direct thread gets its pair key.
#[derive(Debug, Clone, Copy, Default)]
pub struct StartThread {
    add: AddParticipant,
}

impl StartThread {
    /// The action.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            add: AddParticipant::new(),
        }
    }

    /// Starts `input`.
    ///
    /// # Errors
    ///
    /// [`MessagesError::ContextMismatch`], [`MessagesError::DirectThreadTakesTwo`], a
    /// participant error, or a database error (a unique violation for a direct pair that has a
    /// thread already).
    pub async fn execute(&self, input: NewThread) -> Result<Thread, MessagesError> {
        let context = context::for_new_thread(input.context.as_ref()).await?;
        let config = MessagesConfig::current();
        let participants: Vec<ModelRef> = input
            .participants
            .iter()
            .map(keys::normalise)
            .collect::<Result<_, _>>()?;
        let direct_key = if input.is_direct {
            match input.direct_key.clone() {
                Some(key) => Some(key),
                None => pair_key(&participants, context.as_ref())?,
            }
        } else {
            None
        };
        let is_public = !input.is_direct && input.is_public.unwrap_or(config.public_by_default);
        let everyone_can_join = !input.is_direct && input.everyone_can_join.unwrap_or(config.everyone_can_join);
        let (context_type, context_id) = match &context {
            Some(context) => (Some(context.kind.clone()), Some(keys::key(context)?)),
            None => (None, None),
        };
        let add = self.add;
        let is_direct = input.is_direct;
        let name = input.name.clone();
        let thread = Box::pin(committed::transaction(async move || {
            let thread = create!(Thread {
                name,
                is_public,
                everyone_can_join,
                is_direct,
                direct_key,
                last_activity_at: time::now(),
                context_type,
                context_id,
            })
            .await?;
            for (index, participant) in participants.into_iter().enumerate() {
                let role = match (is_direct, index) {
                    (true, _) => None,
                    (false, 0) => Some(ParticipantRole::Owner),
                    (false, _) => Some(ParticipantRole::Member),
                };
                let mut joining = NewParticipant::new(&thread, participant);
                joining.role = role;
                joining.creating_thread = true;
                add.execute(joining).await?;
            }
            Ok(thread)
        }))
        .await?;
        let thread = Thread::query().find(thread.id).await?.unwrap_or(thread);
        // After the write: a failing host listener is reported, never returned (no retry
        // may store the write twice).
        committed::reported(
            ThreadCreated { thread: thread.clone() }
                .dispatch()
                .await
                .map_err(MessagesError::lift),
        );
        committed::reported(broadcasts::thread_created(&thread).await);
        Ok(thread)
    }
}

/// The pair key of a direct thread's distinct participants: none, one (a note to self) or two.
fn pair_key(participants: &[ModelRef], context: Option<&ModelRef>) -> Result<Option<String>, MessagesError> {
    let mut sides: Vec<&ModelRef> = Vec::new();
    for participant in participants {
        if !sides.iter().any(|side| keys::same(side, participant)) {
            sides.push(participant);
        }
    }
    match sides.as_slice() {
        [] => Ok(None),
        [only] => Thread::direct_key_for(only, only, context).map(Some),
        [first, second] => Thread::direct_key_for(first, second, context).map(Some),
        _ => Err(MessagesError::DirectThreadTakesTwo),
    }
}
