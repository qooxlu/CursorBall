//! D3D11 resources live exclusively on the render thread.
use crate::{config::Config, motion::*};
use std::ptr::null_mut;
use windows::{
    Win32::{
        Foundation::{HWND, RECT, WAIT_TIMEOUT},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, Result},
};
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::WaitForSingleObject};
const VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vs.cso"));
const PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ps.cso"));
type Row = [f32; 4];
// Match FrameCB in common.hlsl, including the stride of array elements.
#[repr(C, align(16))]
struct Uniforms {
    viewport: Row,
    quad: [Row; 2],
    trail_bounds: Row,
    head: Row,
    geom: Row,
    click: Row,
    style: Row,
    shape: Row,
    variant: Row,
    colors: [Row; 5],
    slash: Row,
    nodes: [Row; MAX_NODES],
    segments: [Row; MAX_SPARKS],
    styles: [Row; MAX_SPARKS],
}
const _: () = assert!(size_of::<Uniforms>() == 3328);
impl Uniforms {
    fn new(f: &Frame, c: &Config, show: bool, viewport: Row) -> Self {
        let [x, y, w, h] = viewport;
        let (mut colors, alpha, glow) = c.palette();
        if c.trail.color_mode == crate::config::TrailColorMode::Random {
            colors[3][..3].copy_from_slice(&f.random_trail_color);
            colors[4][..3].copy_from_slice(&f.random_trail_color);
        }
        let heat = if c.effects.speed_colors {
            smooth(
                0.0,
                2.0 * (c.motion.morph_full_speed - c.motion.morph_start_speed),
                f.speed - c.motion.morph_start_speed,
            )
        } else {
            0.0
        };
        let [a, b, d, e] = f.corners;
        let Bounds(l, t, r, bottom) = f.trail_bounds;
        let mut u = Self {
            viewport,
            quad: [
                [a.0 - x, a.1 - y, b.0 - x, b.1 - y],
                [d.0 - x, d.1 - y, e.0 - x, e.1 - y],
            ],
            trail_bounds: if l < r && t < bottom {
                [l - x, t - y, r - x, bottom - y]
            } else {
                [0.0, 0.0, w, h]
            },
            head: [f.head.0 - x, f.head.1 - y, f.morph, f.angle],
            geom: [
                c.cursor.size * f.dpi,
                c.radius(f.dpi),
                f.dpi,
                show as u8 as f32,
            ],
            click: [f.scale, f.pulse, f.click.0 - x, f.click.1 - y],
            style: [alpha, glow, f.trail.len().min(MAX_NODES) as f32, f.opacity],
            shape: [f.from as u8 as f32, f.shape as u8 as f32, f.blend, f.spin],
            variant: [3.0, 4.0, f.time, heat],
            colors,
            slash: [0.0, 0.0, 0.0, f.fluid_time],
            nodes: [[0.0; 4]; MAX_NODES],
            segments: [[0.0; 4]; MAX_SPARKS],
            styles: [[0.0; 4]; MAX_SPARKS],
        };
        if c.effects.slash_effect && f.slash > 0.0 && f.trail.len() > 1 {
            let Point(dx, dy) = f.trail[0].p - f.trail[1].p;
            let len = dx.hypot(dy);
            if len > 0.001 {
                u.slash[..3].copy_from_slice(&[dx / len, dy / len, f.slash]);
            }
        }
        for (row, n) in u.nodes.iter_mut().zip(&f.trail) {
            *row = [n.p.0 - x, n.p.1 - y, n.radius, n.alpha];
        }
        for (i, (n, d)) in f.sparks.iter().take(MAX_SPARKS).enumerate() {
            u.segments[i] = [n.p.0 - x, n.p.1 - y, d.0, d.1];
            u.styles[i] = [n.radius, n.alpha, 0.0, 0.0];
        }
        u
    }
}
pub struct Gpu {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    cb: ID3D11Buffer,
}
impl Gpu {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut ctx = None;
            for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                let result = D3D11CreateDevice(
                    None,
                    driver,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&[
                        D3D_FEATURE_LEVEL_11_0,
                        D3D_FEATURE_LEVEL_10_1,
                        D3D_FEATURE_LEVEL_10_0,
                    ]),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut ctx),
                );
                if result.is_ok() {
                    break;
                }
                if driver == D3D_DRIVER_TYPE_WARP {
                    result?;
                }
            }
            let device = device.unwrap();
            let ctx = ctx.unwrap();
            let _ = device.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
            let mut vs = None;
            let mut ps = None;
            device.CreateVertexShader(VS, None, Some(&mut vs))?;
            device.CreatePixelShader(PS, None, Some(&mut ps))?;
            let mut cb = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Uniforms>() as _,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as _,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as _,
                    ..Default::default()
                },
                None,
                Some(&mut cb),
            )?;
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: 15,
            };
            let mut blend = None;
            device.CreateBlendState(&bd, Some(&mut blend))?;
            let mut rast = None;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rast),
            )?;
            ctx.VSSetShader(vs.as_ref(), None);
            ctx.PSSetShader(ps.as_ref(), None);
            ctx.VSSetConstantBuffers(0, Some(std::slice::from_ref(&cb)));
            ctx.PSSetConstantBuffers(0, Some(std::slice::from_ref(&cb)));
            ctx.OMSetBlendState(blend.as_ref(), None, u32::MAX);
            ctx.RSSetState(rast.as_ref());
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            Ok(Self {
                device,
                ctx,
                cb: cb.unwrap(),
            })
        }
    }
    fn view(&self, tex: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        unsafe {
            let mut v = None;
            self.device
                .CreateRenderTargetView(tex, None, Some(&mut v))?;
            Ok(v.unwrap())
        }
    }
    fn draw(
        &self,
        target: &ID3D11RenderTargetView,
        f: &Frame,
        c: &Config,
        show: bool,
        viewport: Row,
    ) -> Result<()> {
        let [x, y, w, h] = viewport;
        let Bounds(l, t, r, b) = f.bounds;
        let data = Uniforms::new(f, c, show, viewport);
        unsafe {
            let ctx = &self.ctx;
            ctx.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w,
                Height: h,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            ctx.RSSetScissorRects(Some(&[RECT {
                left: ((l - x).floor() as i32 - 2).max(0),
                top: ((t - y).floor() as i32 - 2).max(0),
                right: ((r - x).ceil() as i32 + 2).min(w as i32),
                bottom: ((b - y).ceil() as i32 + 2).min(h as i32),
            }]));
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&self.cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            mapped.pData.cast::<Uniforms>().write_unaligned(data);
            ctx.Unmap(&self.cb, 0);
            ctx.DrawInstanced(4, 1 + f.sparks.len().min(MAX_SPARKS) as u32, 0, 0);
            Ok(())
        }
    }
    pub fn offscreen(&self, width: u32, height: u32, cells: &[(Frame, Config)]) -> Result<Vec<u8>> {
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as _,
                ..Default::default()
            };
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.unwrap();
            let target = self.view(&tex)?;
            self.ctx.ClearRenderTargetView(&target, &[0.0; 4]);
            for (f, c) in cells {
                self.draw(&target, f, c, true, [0.0, 0.0, width as f32, height as f32])?;
            }
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as _;
            let mut stage = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut stage))?;
            let stage = stage.unwrap();
            self.ctx.CopyResource(&stage, &tex);
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for (i, row) in pixels.chunks_exact_mut(width as usize * 4).enumerate() {
                std::ptr::copy_nonoverlapping(
                    mapped.pData.cast::<u8>().add(i * mapped.RowPitch as usize),
                    row.as_mut_ptr(),
                    row.len(),
                );
            }
            self.ctx.Unmap(&stage, 0);
            Ok(pixels)
        }
    }
}
#[derive(Clone, Copy)]
pub struct Screen {
    pub hwnd: usize,
    pub viewport: Row,
    pub dpi: f32,
    pub hz: f64,
}
struct Surface {
    screen: Screen,
    chain: IDXGISwapChain1,
    view: ID3D11RenderTargetView,
    _target: IDCompositionTarget,
    wait: *mut std::ffi::c_void,
    dirty: bool,
}
impl Drop for Surface {
    fn drop(&mut self) {
        if !self.wait.is_null() {
            unsafe {
                CloseHandle(self.wait);
            }
        }
    }
}
pub struct Renderer {
    surfaces: Vec<Surface>,
    composition: IDCompositionDevice,
    gpu: Gpu,
}
impl Renderer {
    pub fn new(screens: &[Screen]) -> Result<Self> {
        unsafe {
            let gpu = Gpu::new()?;
            let dxgi: IDXGIDevice = gpu.device.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let mut surfaces = Vec::new();
            for &screen in screens {
                let [_, _, w, h] = screen.viewport;
                let mut desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w as _,
                    Height: h as _,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    Scaling: DXGI_SCALING_STRETCH,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as _,
                    ..Default::default()
                };
                let chain = factory
                    .CreateSwapChainForComposition(&gpu.device, &desc, None)
                    .or_else(|_| {
                        desc.Flags = 0;
                        factory.CreateSwapChainForComposition(&gpu.device, &desc, None)
                    })?;
                let view = gpu.view(&chain.GetBuffer(0)?)?;
                let target = composition.CreateTargetForHwnd(HWND(screen.hwnd as _), true)?;
                let visual = composition.CreateVisual()?;
                visual.SetContent(&chain)?;
                target.SetRoot(&visual)?;
                gpu.ctx.ClearRenderTargetView(&view, &[0.0; 4]);
                chain.Present(0, DXGI_PRESENT(0)).ok()?;
                let mut wait = null_mut();
                if desc.Flags != 0 {
                    let sc: IDXGISwapChain2 = chain.cast()?;
                    sc.SetMaximumFrameLatency(1)?;
                    wait = sc.GetFrameLatencyWaitableObject().0;
                }
                surfaces.push(Surface {
                    screen,
                    chain,
                    view,
                    _target: target,
                    wait,
                    dirty: false,
                });
            }
            composition.Commit()?;
            Ok(Self {
                surfaces,
                composition,
                gpu,
            })
        }
    }
    pub fn render(
        &mut self,
        f: Option<&Frame>,
        c: &Config,
        show: bool,
        force: bool,
    ) -> Result<bool> {
        let mut ready = true;
        let mut commit = false;
        for s in &mut self.surfaces {
            let [x, y, w, h] = s.screen.viewport;
            let hit = f.filter(|f| {
                let Bounds(l, t, r, b) = f.bounds;
                l < x + w && r > x && t < y + h && b > y
            });
            if hit.is_none() && !s.dirty {
                continue;
            }
            unsafe {
                if !s.wait.is_null()
                    && WaitForSingleObject(s.wait, if force { 10 } else { 1 }) == WAIT_TIMEOUT.0
                    && !force
                {
                    ready = false;
                    continue;
                }
                self.gpu.ctx.ClearRenderTargetView(&s.view, &[0.0; 4]);
                if let Some(f) = hit {
                    self.gpu.draw(&s.view, f, c, show, s.screen.viewport)?;
                }
                let hr = s.chain.Present(0, DXGI_PRESENT_DO_NOT_WAIT);
                if hr == DXGI_ERROR_WAS_STILL_DRAWING {
                    s.dirty = true;
                    ready = false;
                } else {
                    hr.ok()?;
                    s.dirty = hit.is_some();
                    commit = true;
                }
            }
        }
        if commit {
            unsafe {
                self.composition.Commit()?;
            }
        }
        Ok(ready)
    }
}
