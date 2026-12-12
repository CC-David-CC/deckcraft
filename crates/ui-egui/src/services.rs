/// Successful native host adoption, captured while the new document is still identified.
/// No account path, server revision or permission is inferred from these editor fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOpenOutcome {
    pub document_id: u64,
    pub revision: u64,
    pub source_path: Option<String>,
}

/// Identity captured at serialization, before dispatch to the host.
#[derive(Clone, Debug)]
pub struct HostSaveContext {
    pub id: String,
    pub document: u64,
    pub revision: u64,
}

/// Dispatch a document save. `Ok` means accepted for delivery, never durable success.
/// The host must later send `InboxEvent::HostSaved` or `HostSaveFailed` for this id.
pub type HostSaveFn = Box<dyn FnMut(&str, &[u8], bool, &HostSaveContext) -> Result<(), String>>;

#[derive(Clone, Debug)]
pub enum InboxEvent {
    /// Durable confirmation for the exact dispatched snapshot.
    HostSaved { id: String },
    /// Failure or uncertainty: keep edits and the prior resource identity.
    HostSaveFailed { id: String, error: String, uncertain: bool },
}
pub type Inbox = std::sync::Arc<std::sync::Mutex<Vec<InboxEvent>>>;
/// The browser-owned connection to the presenter window.
pub type HostRequest = Box<dyn FnMut(&str, serde_json::Value, u64, u64)>;
#[derive(Default)]
pub struct Services {
    pub host_request: Option<HostRequest>,
    pub host_save: Option<HostSaveFn>,
    pub inbox: Option<Inbox>,
    /// Presenter popup link; absent on native hosts.
    pub presenter: Option<Box<dyn craft::web_host::link::WindowLink>>,
}
