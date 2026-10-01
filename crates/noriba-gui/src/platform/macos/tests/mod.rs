//! Unit tests for the macOS platform layer, one child module per theme
//! (split from a single `tests.rs` in v0.5.0-mac.5a Task 0). Compiled by
//! `cargo check-mac`, executed on macOS hosts. Shared fixtures live here.

use std::sync::{Arc, Mutex};

use crate::app::App;
use crate::platform::macos::event_loop::{MacHost, MacInputHost};
use crate::platform::macos::redraw::{PostFn, RedrawScheduler};

mod boot;
mod dnd;
mod geometry;
mod hosting;
mod ime;
mod keyboard;
mod menu;
mod mouse;
mod notify;
mod option_meta;
mod power;
mod quit;
mod screen;
mod seams;
mod services;

type Block = Box<dyn FnOnce() + Send>;

/// A stand-in for the GCD main queue: collects posted blocks so the
/// test decides when they "run".
fn local_queue() -> (Arc<PostFn>, Arc<Mutex<Vec<Block>>>) {
    let queue: Arc<Mutex<Vec<Block>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = queue.clone();
    let post: Arc<PostFn> = Arc::new(move |block| sink.lock().unwrap().push(block));
    (post, queue)
}

fn test_host() -> Option<MacHost> {
    match App::new_test_app() {
        Ok(app) => Some(MacHost::new(
            app,
            MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
        )),
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "macos::tests::test_host",
                &format!("App::new_test_app failed: {e:?}"),
            );
            None
        }
    }
}

fn seeded_host() -> Option<(MacHost, Arc<Mutex<noriba_pty::FakePty>>)> {
    let mut host = test_host()?;
    let (_tid, fake) = host.app.test_seed_fake_session();
    Some((host, fake))
}

fn outgoing(fake: &Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}
