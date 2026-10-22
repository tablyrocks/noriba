//! v0.5.17: shapes the reply panel's node from `AppState.remote_input` and
//! words its status line (spec §5: the copy is the builder's).

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::{
    HeaderAction, MainTerminalContainer, RemoteInputPanelLayout, StatusLabel, StatusTone,
};

use noriba_messaging::mirror::MAX_INPUT_TEXT;

use crate::state::app_state::AppState;
use crate::state::remote_input::{ReplyBlocked, ReplyFailure, ReplyStatus, reply_blocked};
use crate::widget_tree::node::{RemoteInputPanelView, WidgetNode};

/// The panel node for the main terminal card at `main_rect`, or `None` while
/// no panel is open for the active terminal. Lays the panel out under the
/// card's reply button and writes the field's rect back into the state (the
/// IME caret and click routing read it from there).
pub(super) fn remote_input_panel_node(state: &mut AppState, main_rect: Rect) -> Option<WidgetNode> {
    let tid = state.remote_input.as_ref()?.tid;
    if state.active_terminal != Some(tid) {
        return None;
    }
    let anchor = MainTerminalContainer::new(main_rect, "")
        .with_header_action(HeaderAction::Reply)
        .reply_button()
        .rect;
    let layout = RemoteInputPanelLayout::new(anchor, main_rect);
    let blocked = reply_blocked(&state.remote, state.remote_input.as_ref()?);
    let panel = state.remote_input.as_mut()?;
    panel.field.rect = layout.field;
    let keys_enabled = blocked.is_none();
    Some(WidgetNode::RemoteInputPanel {
        view: Box::new(RemoteInputPanelView {
            tid,
            layout,
            field: panel.field.clone(),
            keys_enabled,
            send_enabled: keys_enabled && !panel.field.text.is_empty(),
            status: status_label(blocked, panel.last_result),
        }),
    })
}

/// The status line: why nothing can be sent, else how the last reply went.
pub fn status_label(
    blocked: Option<ReplyBlocked>,
    last: Option<ReplyStatus>,
) -> Option<StatusLabel> {
    let (text, tone) = match (blocked, last) {
        (Some(ReplyBlocked::OldPeer), _) => (
            "相手の noriba が古いため送れません (v0.5.17 以降が必要)".to_string(),
            StatusTone::Waiting,
        ),
        (Some(ReplyBlocked::Stale), _) => (
            "接続が切れかけているため送れません".to_string(),
            StatusTone::Waiting,
        ),
        (None, None) => return None,
        (None, Some(ReplyStatus::Delivered)) => ("届きました".to_string(), StatusTone::Success),
        (None, Some(ReplyStatus::Unknown)) => {
            ("届いたか分かりません".to_string(), StatusTone::Waiting)
        }
        (None, Some(ReplyStatus::Failed(why))) => (failure_text(why), StatusTone::Failed),
    };
    Some(StatusLabel { text, tone })
}

fn failure_text(why: ReplyFailure) -> String {
    let reason = match why {
        ReplyFailure::TooLong => {
            return format!("長すぎるため送れません ({MAX_INPUT_TEXT} バイトまで)");
        }
        ReplyFailure::NotJoined => "端末が join していません",
        ReplyFailure::NotRunning => "シェルが終了しています",
        ReplyFailure::Refused => "断られました",
        ReplyFailure::Disconnected => "接続が切れました",
        ReplyFailure::NoConnection => "接続がありません",
    };
    format!("届きませんでした ({reason})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(blocked: Option<ReplyBlocked>, last: Option<ReplyStatus>) -> Option<String> {
        status_label(blocked, last).map(|l| l.text)
    }

    #[test]
    fn a_block_outranks_the_last_result_and_nothing_shows_before_any() {
        assert_eq!(text(None, None), None);
        assert_eq!(
            text(Some(ReplyBlocked::Stale), None).as_deref(),
            Some("接続が切れかけているため送れません")
        );
        assert_eq!(
            text(Some(ReplyBlocked::OldPeer), Some(ReplyStatus::Delivered)).as_deref(),
            Some("相手の noriba が古いため送れません (v0.5.17 以降が必要)")
        );
        assert_eq!(
            text(None, Some(ReplyStatus::Delivered)).as_deref(),
            Some("届きました")
        );
        assert_eq!(
            text(None, Some(ReplyStatus::Unknown)).as_deref(),
            Some("届いたか分かりません")
        );
        assert_eq!(
            text(None, Some(ReplyStatus::Failed(ReplyFailure::TooLong))).as_deref(),
            Some("長すぎるため送れません (4096 バイトまで)")
        );
        assert_eq!(
            status_label(None, Some(ReplyStatus::Failed(ReplyFailure::NotRunning))).map(|l| l.tone),
            Some(StatusTone::Failed)
        );
    }
}
