#![cfg(target_os = "windows")]

use noriba_render::GraphicsDevice;

#[test]
fn graphics_device_initializes_without_error() {
    let dev = GraphicsDevice::new().expect("GraphicsDevice::new should succeed on Windows");
    // Just prove we hold references to the two factories.
    let _ = dev.d2d_context();
    let _ = dev.dwrite_factory();
}
