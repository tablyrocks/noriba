//! What the platform web view tells the App, and what the App tells it.

use std::path::PathBuf;

use super::state::Security;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
    BeforeUnload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogAnswer {
    Ok,
    Cancel,
    Text(String),
    Leave,
    Stay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockedKind {
    ExternalApp,
    Scheme,
    Permission,
    Certificate,
    Download,
    /// A pop-up without a user gesture, or from a cross-origin frame.
    Popup,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowserEvent {
    Created,
    Unavailable(String),
    /// A new document committed: bumps `document_seq` (spec §5.14). Not sent
    /// for a navigation that never commits (a download, a 204, an abort) or
    /// for a same-document change.
    NavigationStarting,
    Navigated {
        url: String,
        can_go_back: bool,
        can_go_forward: bool,
        security: Security,
    },
    TitleChanged(String),
    LoadingChanged(bool),
    Blocked {
        what: BlockedKind,
    },
    DownloadSaved {
        file_name: String,
        path: PathBuf,
    },
    DownloadConfirm {
        request: u64,
        file_name: String,
    },
    Dialog {
        request: u64,
        kind: DialogKind,
        domain: String,
        message: String,
        default_text: String,
    },
    Crashed,
    BrowserProcessExited,
    Focus(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum BrowserCommand {
    Back,
    Forward,
    Reload,
    Stop,
    AnswerDialog { request: u64, answer: DialogAnswer },
    ResolveDownload { request: u64, keep: bool },
    Close,
}
