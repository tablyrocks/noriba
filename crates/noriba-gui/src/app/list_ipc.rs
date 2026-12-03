//! #298: the two `noriba-cli list` requests. A list belongs to the terminal
//! that asked; nothing here can name another terminal's list.

use noriba_viewer::protocol::{IpcRequest, IpcResponse};

use super::App;
use super::viewer::tid_of;

impl App {
    /// Answer `ListSet` / `ListClear`. The rows are checked again here: the
    /// CLI is not the only program that can write to the endpoint.
    pub(super) fn answer_list_request(&mut self, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::ListSet {
                terminal,
                title,
                rows,
                display_only,
            } => {
                let Some(tid) = tid_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if let Err(e) = noriba_viewer::list::validate(title.as_deref(), &rows) {
                    return IpcResponse::err(format!("list set: {e}"));
                }
                for (i, row) in rows.iter().enumerate() {
                    if let Some(noriba_viewer::list::ListOpen::Url { url }) = &row.open
                        && crate::viewer::url::validate_link_web(url).is_none()
                    {
                        return IpcResponse::err(format!(
                            "list set: row {}: the URL cannot be opened",
                            i + 1
                        ));
                    }
                }
                let count = rows.len();
                if rows.is_empty() {
                    self.state.lists.clear(tid);
                } else {
                    self.state.lists.replace(tid, title, rows, display_only);
                }
                self.list_changed();
                IpcResponse::ok_with_data(count.to_string())
            }
            IpcRequest::ListClear { terminal } => {
                let Some(tid) = tid_of(&terminal, &self.state) else {
                    return IpcResponse::err("unknown terminal");
                };
                if self.state.lists.clear(tid) {
                    self.list_changed();
                }
                IpcResponse::ok()
            }
            _ => unreachable!("only list requests are answered by answer_list_request"),
        }
    }

    /// The pane appeared, changed or went away: a full frame (a macOS
    /// partial frame would leave part of the old pane).
    pub(super) fn list_changed(&mut self) {
        self.frame_policy.note_external_change();
        self.invalidate();
    }
}
