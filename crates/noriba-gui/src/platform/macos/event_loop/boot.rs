//! How `TerminalView` builds its `App` (v0.4.18 spec §3.2 C2): the
//! product boot, or a hermetic test boot on the same real view / Window /
//! Metal layer. Split out of `view.rs` to keep it under 1,000 lines.

use objc2_foundation::MainThreadMarker;

use noriba_render::RenderBackend;
use noriba_render::metal::MetalBackend;

use crate::app::{App, TestBoot};
use crate::platform::macos::geometry::{backing_scale_factor, physical_size};
use crate::platform::macos::window::Window;

use super::{BootArgs, MacHost, MacInputHost, TerminalView};

/// What `App` is built from: the product's startup plan, or a test boot.
pub enum AppBoot {
    /// Both variants are boxed (clippy `large_enum_variant`).
    Production(Box<BootArgs>),
    #[doc(hidden)]
    Test(Box<TestBoot>),
}

impl TerminalView {
    /// Build the Metal backend, `Window` and `App`, install the host, then
    /// wire the render callback and tick timers (spec §4.7). Call after
    /// the view is its window's content view.
    pub(super) fn boot_with(&self, mtm: MainThreadMarker, boot: AppBoot) -> anyhow::Result<()> {
        let scale = backing_scale_factor(self);
        let layer = self.metal_layer();
        layer.setContentsScale(scale);
        let size = self.bounds().size;
        let (w_px, h_px) = physical_size(size.width, size.height, scale);

        let mut backend = MetalBackend::new(layer)
            .map_err(|e| anyhow::anyhow!("failed to create MetalBackend: {e:?}"))?;
        backend
            .resize(w_px, h_px)
            .map_err(|e| anyhow::anyhow!("failed to size MetalBackend: {e:?}"))?;

        let redraw = self.redraw_scheduler();
        let window = Window::new(mtm, self, redraw.clone());
        self.set_window_services(window.clone());
        let app = match boot {
            AppBoot::Production(args) => {
                let args = *args;
                let wake = window.make_wake_fn();
                App::new_macos(
                    backend,
                    window,
                    wake,
                    &args.config,
                    scale as f32,
                    args.workspace,
                    args.cli_shell,
                    args.settings,
                    args.cli,
                    args.previous_crashes,
                    args.persistence,
                    args.hook_dir,
                    args.lang,
                    args.viewer_ipc,
                )?
            }
            AppBoot::Test(test) => {
                App::new_test_app_on_macos(backend, window, scale as f32, *test)?
            }
        };

        self.install_host(MacHost::new(app, MacInputHost::new(redraw, scale)));
        self.install_callbacks(mtm);
        // Apply anything AppKit delivered while the host did not exist yet
        // (the `setContentView:` resize, early focus).
        self.drain_pending_inputs();
        Ok(())
    }
}
