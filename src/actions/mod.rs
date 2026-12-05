//! The use cases: one struct per action, each with one `execute`.

mod add_participant;
mod archive_thread;
mod delete_message;
mod edit_message;
mod find_or_create_direct_thread;
mod leave_thread;
mod mark_read;
mod prune_messages;
mod remove_participant;
mod rename_thread;
pub(crate) mod send_message;
mod set_participant_role;
mod signal_typing;
mod start_thread;
mod transfer_ownership;

pub use add_participant::AddParticipant;
pub use archive_thread::ArchiveThread;
pub use delete_message::DeleteMessage;
pub use edit_message::EditMessage;
pub use find_or_create_direct_thread::FindOrCreateDirectThread;
pub use leave_thread::LeaveThread;
pub use mark_read::MarkRead;
pub use prune_messages::PruneMessages;
pub use remove_participant::RemoveParticipant;
pub use rename_thread::RenameThread;
pub use send_message::SendMessage;
pub use set_participant_role::SetParticipantRole;
pub use signal_typing::SignalTyping;
pub use start_thread::StartThread;
pub use transfer_ownership::TransferOwnership;
