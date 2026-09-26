use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED;
use windows::Win32::Graphics::Direct2D::{
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::Interface;

use crate::RenderError;

pub(crate) struct GraphicsDevice {
    /// Held only to keep the factory alive for the context's lifetime.
    _d2d_factory: ID2D1Factory1,
    pub(crate) dwrite_factory: IDWriteFactory,
    pub(crate) d3d_device: ID3D11Device,
    /// Held only to keep the device alive for the context's lifetime.
    _d2d_device: ID2D1Device,
    pub(crate) d2d_context: ID2D1DeviceContext,
}

fn hr<E: std::fmt::Display>(msg: &str, e: E) -> RenderError {
    RenderError::Hr(format!("{msg}: {e}"))
}

impl GraphicsDevice {
    pub(crate) fn new() -> Result<Self, RenderError> {
        unsafe {
            let options = D2D1_FACTORY_OPTIONS::default();
            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&options))
                    .map_err(|e| hr("D2D1CreateFactory", e))?;

            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| hr("DWriteCreateFactory", e))?;

            let mut d3d_device: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                None,
            )
            .map_err(|e| hr("D3D11CreateDevice", e))?;
            let d3d_device =
                d3d_device.ok_or_else(|| RenderError::Init("D3D11 device missing".into()))?;

            let dxgi_device: IDXGIDevice =
                d3d_device.cast().map_err(|e| hr("cast IDXGIDevice", e))?;
            let d2d_device = d2d_factory
                .CreateDevice(&dxgi_device)
                .map_err(|e| hr("CreateDevice", e))?;
            let d2d_context = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| hr("CreateDeviceContext", e))?;

            // Reference to keep the D2D1_ALPHA_MODE_* import used (silences dead-code lint).
            let _ = D2D1_ALPHA_MODE_PREMULTIPLIED;

            Ok(Self {
                _d2d_factory: d2d_factory,
                dwrite_factory,
                d3d_device,
                _d2d_device: d2d_device,
                d2d_context,
            })
        }
    }

    pub(crate) fn context(&self) -> &ID2D1DeviceContext {
        &self.d2d_context
    }

    pub(crate) fn dwrite_factory(&self) -> &IDWriteFactory {
        &self.dwrite_factory
    }
}
