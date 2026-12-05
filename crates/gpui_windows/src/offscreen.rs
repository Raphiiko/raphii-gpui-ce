use std::{ffi::c_void, sync::Arc};

use anyhow::{Context as _, Result};
use gpui::{DevicePixels, GpuSpecs, PlatformAtlas, Scene, Size, WindowBackgroundAppearance};
use windows::core::Interface as _;

use crate::{DirectXDevices, DirectXRenderer};

/// Renders GPUI scenes into a Direct3D 11 texture instead of a window, for hosts that composite
/// the result themselves (for example a VR overlay).
///
/// The texture is `DXGI_FORMAT_B8G8R8A8_UNORM` with premultiplied alpha, cleared to transparent
/// every frame. All calls must happen on the thread that created the renderer.
pub struct OffscreenRenderer {
    preferred_adapter: Option<u32>,
    renderer: DirectXRenderer,
}

impl OffscreenRenderer {
    /// `preferred_adapter` is a DXGI `EnumAdapters` index to try first. Render on the adapter
    /// that will consume the texture, or the consumer has to copy it across GPUs.
    pub fn new(preferred_adapter: Option<u32>) -> Result<Self> {
        let devices = DirectXDevices::new_preferring_adapter(preferred_adapter)
            .context("Creating DirectX devices")?;
        let renderer = DirectXRenderer::new_offscreen(&devices)?;
        Ok(Self {
            preferred_adapter,
            renderer,
        })
    }

    pub fn resize(&mut self, size: Size<DevicePixels>) -> Result<()> {
        self.renderer.resize(size)
    }

    /// Renders `scene` into the texture. Recovers from a lost device by recreating the device;
    /// the frame after a recovery is skipped, so call [`Self::texture`] again afterwards.
    pub fn draw(&mut self, scene: &Scene) -> Result<()> {
        let result = self
            .renderer
            .draw(scene, WindowBackgroundAppearance::Transparent);
        if result.is_err() && self.device_lost() {
            let devices = DirectXDevices::new_preferring_adapter(self.preferred_adapter)
                .context("Recreating DirectX devices")?;
            self.renderer.handle_device_lost(&devices)?;
            self.renderer.mark_drawable();
            return Ok(());
        }
        result
    }

    /// Renders `scene` and reads it back as premultiplied RGBA, for previews and tests.
    pub fn render_to_image(&mut self, scene: &Scene) -> Result<image::RgbaImage> {
        self.renderer
            .render_to_image(scene, WindowBackgroundAppearance::Transparent)
    }

    /// The raw `ID3D11Texture2D*` holding the last drawn frame. It stays valid until the next
    /// [`Self::resize`] or device recovery; the renderer keeps its own reference.
    pub fn texture(&self) -> Option<*mut c_void> {
        self.renderer
            .render_target()
            .map(|texture| texture.as_raw())
    }

    pub fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.renderer.sprite_atlas()
    }

    pub fn gpu_specs(&self) -> Result<GpuSpecs> {
        self.renderer.gpu_specs()
    }

    fn device_lost(&self) -> bool {
        self.renderer.device_removed_reason().is_err()
    }
}
