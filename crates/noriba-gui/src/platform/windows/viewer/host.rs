use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
use windows::Win32::Foundation::HWND;

use super::webview::WebView;
use super::{Internal, ViewerEvent, ViewerHostConfig};
use crate::viewer::surface::ViewerSurfaceSpec;

pub(super) enum Phase {
    Idle,
    Creating,
    Ready(Box<WebView>),
    Failed(String),
}

pub(super) struct ViewerHost {
    pub(super) hwnd: HWND,
    pub(super) cfg: ViewerHostConfig,
    pub(super) phase: Phase,
    pub(super) declared: Option<ViewerSurfaceSpec>,
    /// What `SetIsVisible` last received.
    pub(super) visible: Option<bool>,
    /// The environment between its creation and the controller's.
    pub(super) pending_env: Option<ICoreWebView2Environment>,
}

impl ViewerHost {
    pub(super) fn new(hwnd: HWND, cfg: ViewerHostConfig) -> Self {
        Self {
            hwnd,
            cfg,
            phase: Phase::Idle,
            declared: None,
            visible: None,
            pending_env: None,
        }
    }

    pub(super) fn on_internal(&mut self, item: Internal) {
        match item {
            Internal::EnvironmentCreated(Ok(env)) => {
                if let Err(e) = WebView::create_controller(self.hwnd, &env) {
                    self.fail(e);
                } else {
                    self.pending_env = Some(env);
                }
            }
            Internal::EnvironmentCreated(Err(e)) | Internal::ControllerCreated(Err(e)) => {
                self.fail(e)
            }
            Internal::ControllerCreated(Ok(cc)) => {
                let Some(env) = self.pending_env.take() else {
                    return self.fail("controller without an environment".into());
                };
                match WebView::attach(self.hwnd, env, cc, &self.cfg.composition) {
                    Ok(wv) => {
                        self.phase = Phase::Ready(Box::new(wv));
                        super::send_event(self.hwnd, ViewerEvent::Created);
                    }
                    Err(e) => self.fail(e),
                }
            }
        }
    }

    fn fail(&mut self, msg: String) {
        tracing::warn!(error = %msg, "viewer WebView2 unavailable");
        self.phase = Phase::Failed(msg.clone());
        super::send_event(self.hwnd, ViewerEvent::Unavailable(msg));
    }

    /// Start creating on the first visible declaration; apply visibility.
    pub(super) fn apply(&mut self) {
        let want = self.declared.as_ref().is_some_and(|s| s.visible);
        if matches!(self.phase, Phase::Idle) && want {
            self.phase = Phase::Creating;
            if let Err(e) = super::ensure_com()
                .and_then(|()| WebView::create_environment(self.hwnd, &self.cfg.data_dir))
            {
                self.fail(e);
            }
            return;
        }
        if let Phase::Ready(wv) = &self.phase
            && self.visible != Some(want)
        {
            wv.set_visible(want);
            self.visible = Some(want);
        }
    }
}
