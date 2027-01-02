//! Direct3D 11 renderer for the native Flex Windows host (`typed_ui::native`).
//!
//! Replays the same `rustflash_render::gpu::GpuScene` solid-fill and gradient
//! triangle streams that `FlexDemo.html` feeds to WebGL2, so the desktop host shares the
//! Flex GPU scene builder with the web build and falls back to the CPU/GDI
//! painter when hardware D3D11 cannot be created.

use rustflash_render::gpu::{
    GpuScene, CMD_CLIP_POP, CMD_CLIP_PUSH, CMD_GRADIENT, CMD_SOLID, CMD_STRIDE, GRAD_STRIDE, RAMP_BYTES,
};
use std::ffi::c_void;
use windows::core::{BOOL, PCSTR};
use windows::Win32::Foundation::{HMODULE, RECT, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const VS_SRC: &[u8] = br#"
cbuffer SceneCB : register(b0) {
    float2 uView;
    float2 uPad;
};
struct VSIn {
    float2 pos : POSITION;
    float4 col : COLOR0;
};
struct PSIn {
    float4 pos : SV_Position;
    float4 col : COLOR0;
};
PSIn vs_main(VSIn i) {
    PSIn o;
    o.pos = float4(i.pos.x / uView.x * 2.0 - 1.0, 1.0 - i.pos.y / uView.y * 2.0, 0.0, 1.0);
    o.col = i.col;
    return o;
}
"#;

const PS_SRC: &[u8] = br#"
cbuffer GradientCB : register(b1) {
    float2 uOutput;
    float2 uScene;
    float4 uM;
    float2 uT;
    float uRampV;
    int uLinear;
    int uMode;
    int uPad;
    int uPad2;
    int uPad3;
};
Texture2D<float4> uRamp : register(t0);
SamplerState uRampSampler : register(s0);
struct PSIn {
    float4 pos : SV_Position;
    float4 col : COLOR0;
};
float4 ps_main(PSIn i) : SV_Target {
    if (uMode == 0) {
        return i.col;
    }
    // Match the WebGL gradient path. D3D's SV_Position already uses a
    // top-left origin, so no additional Y flip is needed here.
    float2 scene_pos = i.pos.xy * (uScene / uOutput);
    float px = floor(scene_pos.x);
    float py = floor(scene_pos.y);
    float gx = (uM.x * px + uM.z * py) / 256.0 + uT.x;
    float gy = (uM.y * px + uM.w * py) / 256.0 + uT.y;
    int idx;
    if (uLinear != 0) {
        idx = (int)floor(gx / 32768.0) + 128;
    } else {
        idx = (int)floor(sqrt(gx * gx + gy * gy) / 16384.0);
    }
    idx = clamp(idx, 0, 256);
    float v = (float(idx) + 0.5) / 257.0;
    return uRamp.Sample(uRampSampler, float2(v, uRampV));
}
"#;

fn compile_shader(src: &[u8], entry: &[u8], target: &[u8]) -> Result<(ID3DBlob, Vec<u8>), String> {
    let mut blob: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let res = unsafe {
        D3DCompile(
            src.as_ptr() as *const c_void,
            src.len(),
            PCSTR::null(),
            None,
            None::<&windows::Win32::Graphics::Direct3D::ID3DInclude>,
            PCSTR::from_raw(entry.as_ptr()),
            PCSTR::from_raw(target.as_ptr()),
            0,
            0,
            &mut blob as *mut Option<ID3DBlob>,
            Some(&mut errors as *mut Option<ID3DBlob>),
        )
    };
    if let Err(e) = res {
        let msg = errors
            .as_ref()
            .map(|b| unsafe {
                let ptr = b.GetBufferPointer() as *const u8;
                let len = b.GetBufferSize();
                String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned()
            })
            .unwrap_or_else(|| format!("HRESULT 0x{:08X}", e.code().0 as u32));
        return Err(format!("D3DCompile failed: {msg}"));
    }
    let blob = blob.ok_or_else(|| "D3DCompile returned no blob".to_string())?;
    let bytes = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
            .to_vec()
    };
    Ok((blob, bytes))
}

/// D3D11 constant-buffer payload; the total size must be 16-byte aligned.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GradientConstants {
    output: [f32; 2],
    scene: [f32; 2],
    m: [f32; 4],
    t: [f32; 2],
    ramp_v: f32,
    linear: i32,
    mode: i32,
    pad: i32,
    pad2: i32,
    pad3: i32,
}

pub struct D3dRenderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain,
    back_buffer: Option<ID3D11Texture2D>,
    msaa_tex: Option<ID3D11Texture2D>,
    rtv: Option<ID3D11RenderTargetView>,
    sample_count: u32,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    raster_state: ID3D11RasterizerState,
    blend_state: ID3D11BlendState,
    gradient_cb: ID3D11Buffer,
    ramp_tex: Option<ID3D11Texture2D>,
    ramp_view: Option<ID3D11ShaderResourceView>,
    ramp_sampler: ID3D11SamplerState,
    ramp_count: usize,
    width: u32,
    height: u32,
}

impl D3dRenderer {
    pub fn new(hwnd: *mut c_void, width: u32, height: u32) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);
        let desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: width,
                Height: height,
                RefreshRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 },
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                ScanlineOrdering: DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED,
                Scaling: DXGI_MODE_SCALING_UNSPECIFIED,
            },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            OutputWindow: HWND(hwnd),
            Windowed: BOOL(1),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            Flags: 0,
        };
        let levels = [
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let mut swap_chain: Option<IDXGISwapChain> = None;
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let mut level = D3D_FEATURE_LEVEL::default();
        unsafe {
            D3D11CreateDeviceAndSwapChain(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&desc),
                Some(&mut swap_chain),
                Some(&mut device),
                Some(&mut level),
                Some(&mut context),
            )
        }
        .map_err(|e| format!("D3D11CreateDeviceAndSwapChain failed: {e}"))?;
        let swap_chain = swap_chain.ok_or_else(|| "no swap chain".to_string())?;
        let device = device.ok_or_else(|| "no D3D11 device".to_string())?;
        let context = context.ok_or_else(|| "no D3D11 context".to_string())?;

        // Pick the highest supported MSAA sample count so thin CJK glyph
        // outlines remain smooth instead of aliasing into broken strokes.
        let sample_count = unsafe {
            [8u32, 4, 2]
                .into_iter()
                .find(|&c| {
                    device
                        .CheckMultisampleQualityLevels(DXGI_FORMAT_B8G8R8A8_UNORM, c)
                        .map(|q| q > 0)
                        .unwrap_or(false)
                })
                .unwrap_or(1)
        };

        let (_vs_blob, vs_bytes) = compile_shader(VS_SRC, b"vs_main\0", b"vs_4_0\0")?;
        let (_ps_blob, ps_bytes) = compile_shader(PS_SRC, b"ps_main\0", b"ps_4_0\0")?;

        let vs = {
            let mut out: Option<ID3D11VertexShader> = None;
            unsafe { device.CreateVertexShader(&vs_bytes, None::<&ID3D11ClassLinkage>, Some(&mut out)) }
                .map_err(|e| format!("CreateVertexShader: {e}"))?;
            out.ok_or_else(|| "no vertex shader".to_string())?
        };
        let ps = {
            let mut out: Option<ID3D11PixelShader> = None;
            unsafe { device.CreatePixelShader(&ps_bytes, None::<&ID3D11ClassLinkage>, Some(&mut out)) }
                .map_err(|e| format!("CreatePixelShader: {e}"))?;
            out.ok_or_else(|| "no pixel shader".to_string())?
        };

        let input_layout = {
            let elems = [
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR::from_raw(b"POSITION\0".as_ptr()),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 0,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR::from_raw(b"COLOR\0".as_ptr()),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    InputSlot: 0,
                    AlignedByteOffset: 8,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
            ];
            let mut out: Option<ID3D11InputLayout> = None;
            unsafe { device.CreateInputLayout(&elems, &vs_bytes, Some(&mut out)) }
                .map_err(|e| format!("CreateInputLayout: {e}"))?;
            out.ok_or_else(|| "no input layout".to_string())?
        };

        let mut raster_desc = D3D11_RASTERIZER_DESC::default();
        raster_desc.FillMode = D3D11_FILL_SOLID;
        raster_desc.CullMode = D3D11_CULL_NONE;
        raster_desc.FrontCounterClockwise = BOOL(0);
        raster_desc.DepthClipEnable = BOOL(1);
        raster_desc.MultisampleEnable = BOOL(if sample_count > 1 { 1 } else { 0 });
        raster_desc.ScissorEnable = BOOL(1);
        let raster_state = {
            let mut out: Option<ID3D11RasterizerState> = None;
            unsafe { device.CreateRasterizerState(&raster_desc, Some(&mut out)) }
                .map_err(|e| format!("CreateRasterizerState: {e}"))?;
            out.ok_or_else(|| "no rasterizer state".to_string())?
        };

        let mut blend_desc = D3D11_BLEND_DESC::default();
        blend_desc.AlphaToCoverageEnable = BOOL(0);
        blend_desc.IndependentBlendEnable = BOOL(0);
        let rt = &mut blend_desc.RenderTarget[0];
        rt.BlendEnable = BOOL(1);
        rt.SrcBlend = D3D11_BLEND_ONE;
        rt.DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
        rt.BlendOp = D3D11_BLEND_OP_ADD;
        rt.SrcBlendAlpha = D3D11_BLEND_ONE;
        rt.DestBlendAlpha = D3D11_BLEND_ZERO;
        rt.BlendOpAlpha = D3D11_BLEND_OP_ADD;
        rt.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8;
        let blend_state = {
            let mut out: Option<ID3D11BlendState> = None;
            unsafe { device.CreateBlendState(&blend_desc, Some(&mut out)) }
                .map_err(|e| format!("CreateBlendState: {e}"))?;
            out.ok_or_else(|| "no blend state".to_string())?
        };

        let (back_buffer, msaa_tex, rtv) = make_targets(
            &device,
            &swap_chain,
            sample_count,
            width,
            height,
        )?;
        let gradient_cb = create_mutable_buffer(
            &device,
            &[GradientConstants::default()],
            std::mem::size_of::<GradientConstants>(),
            D3D11_BIND_CONSTANT_BUFFER,
        )?;
        let ramp_sampler = {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MipLODBias: 0.0,
                MaxAnisotropy: 1,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                BorderColor: [0.0; 4],
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
            };
            let mut out: Option<ID3D11SamplerState> = None;
            unsafe { device.CreateSamplerState(&desc, Some(&mut out)) }
                .map_err(|e| format!("CreateSamplerState: {e}"))?;
            out.ok_or_else(|| "no ramp sampler".to_string())?
        };

        Ok(Self {
            device,
            context,
            swap_chain,
            back_buffer: Some(back_buffer),
            msaa_tex,
            rtv: Some(rtv),
            sample_count,
            vs,
            ps,
            input_layout,
            raster_state,
            blend_state,
            gradient_cb,
            ramp_tex: None,
            ramp_view: None,
            ramp_sampler,
            ramp_count: 0,
            width,
            height,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height {
            return Ok(());
        }
        unsafe {
            self.context.OMSetRenderTargets(None, None::<&ID3D11DepthStencilView>);
            self.context.Flush();
            self.rtv = None;
            self.msaa_tex = None;
            self.back_buffer = None;
            self.swap_chain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
                .map_err(|e| format!("ResizeBuffers: {e}"))?;
        }
        let (back_buffer, msaa_tex, rtv) = make_targets(
            &self.device,
            &self.swap_chain,
            self.sample_count,
            width,
            height,
        )?;
        self.back_buffer = Some(back_buffer);
        self.msaa_tex = msaa_tex;
        self.rtv = Some(rtv);
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Render a Flex GPU scene at its native framebuffer size.
    #[allow(dead_code)]
    pub fn render(&mut self, scene: &GpuScene) -> Result<(), String> {
        let width = scene.view_w.max(1) as u32;
        let height = scene.view_h.max(1) as u32;
        self.render_to(scene, width, height)
    }

    /// Render a scene into a possibly different physical output size.
    /// Scene coordinates remain in framebuffer space; the viewport scales them
    /// to the output window (used for DPI-aware native hosting).
    pub fn render_to(
        &mut self,
        scene: &GpuScene,
        output_width: u32,
        output_height: u32,
    ) -> Result<(), String> {
        let vw = scene.view_w.max(1) as u32;
        let vh = scene.view_h.max(1) as u32;
        let output_width = output_width.max(1);
        let output_height = output_height.max(1);
        self.resize(output_width, output_height)?;
        if scene.grad_count > 0 {
            let mut ramp_data = scene.ramps.clone();
            ramp_data.resize(scene.grad_count * RAMP_BYTES, 0);
            if self.ramp_count != scene.grad_count || self.ramp_tex.is_none() {
                let (tex, view) = make_ramp_texture(&self.device, &ramp_data, scene.grad_count)?;
                self.ramp_tex = Some(tex);
                self.ramp_view = Some(view);
                self.ramp_count = scene.grad_count;
            } else if let Some(tex) = self.ramp_tex.as_ref() {
                unsafe {
                    self.context.UpdateSubresource(
                        tex,
                        0,
                        None,
                        ramp_data.as_ptr() as *const c_void,
                        (257 * 4) as u32,
                        0,
                    );
                }
            }
        }
        if scene.commands.is_empty() || scene.vertices.is_empty() || scene.indices.is_empty() {
            // Still clear/present so resize shows the background color.
        }
        unsafe {
            let bg = scene.bg;
            let clear = [
                ((bg >> 16) & 0xFF) as f32 / 255.0,
                ((bg >> 8) & 0xFF) as f32 / 255.0,
                (bg & 0xFF) as f32 / 255.0,
                1.0,
            ];
            let rtv = self.rtv.as_ref().ok_or_else(|| "no render target view".to_string())?.clone();
            self.context.ClearRenderTargetView(&rtv, &clear);

            self.context.OMSetRenderTargets(
                Some(&[Some(rtv)]),
                None::<&ID3D11DepthStencilView>,
            );
            let viewport = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: output_width as f32,
                Height: output_height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.RSSetState(&self.raster_state);
            let full_scissor = RECT {
                left: 0,
                top: 0,
                right: output_width as i32,
                bottom: output_height as i32,
            };
            self.context.RSSetScissorRects(Some(&[full_scissor]));
            let mut scissor_stack = vec![full_scissor];
            self.context
                .OMSetBlendState(&self.blend_state, None, 0xFFFF_FFFF);
            self.context.IASetInputLayout(&self.input_layout);
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);

            if !scene.commands.is_empty()
                && !scene.vertices.is_empty()
                && !scene.indices.is_empty()
            {
                let vb = create_buffer(
                    &self.device,
                    &scene.vertices,
                    scene.vertices.len() * std::mem::size_of::<rustflash_render::gpu::GpuVertex>(),
                    D3D11_BIND_VERTEX_BUFFER,
                )?;
                let ib = create_buffer(
                    &self.device,
                    &scene.indices,
                    scene.indices.len() * std::mem::size_of::<u32>(),
                    D3D11_BIND_INDEX_BUFFER,
                )?;
                let cb_data = [vw as f32, vh as f32, 0.0f32, 0.0f32];
                let cb = create_buffer(
                    &self.device,
                    &cb_data,
                    std::mem::size_of::<[f32; 4]>(),
                    D3D11_BIND_CONSTANT_BUFFER,
                )?;

                let stride = std::mem::size_of::<rustflash_render::gpu::GpuVertex>() as u32;
                let offset = 0u32;
                let vbs = [Some(vb)];
                self.context.IASetVertexBuffers(0, 1, Some(vbs.as_ptr()), Some(&stride), Some(&offset));
                self.context
                    .IASetIndexBuffer(&ib, DXGI_FORMAT_R32_UINT, 0);
                let cbs = [Some(cb)];
                self.context.VSSetConstantBuffers(0, Some(&cbs));
                let gradient_cb = self.gradient_cb.clone();
                let gradient_cbs = [Some(gradient_cb.clone())];
                self.context.PSSetConstantBuffers(1, Some(&gradient_cbs));
                let samplers = [Some(self.ramp_sampler.clone())];
                self.context.PSSetSamplers(0, Some(&samplers));

                let mut gradient = GradientConstants {
                    output: [output_width as f32, output_height as f32],
                    scene: [vw as f32, vh as f32],
                    ..GradientConstants::default()
                };
                let cmds = &scene.commands;
                let n = cmds.len() / CMD_STRIDE;
                for i in 0..n {
                    let o = i * CMD_STRIDE;
                    let kind = cmds[o];
                    match kind {
                        CMD_SOLID => {
                            gradient.mode = 0;
                            self.context.UpdateSubresource(
                                &gradient_cb,
                                0,
                                None,
                                &gradient as *const GradientConstants as *const c_void,
                                0,
                                0,
                            );
                            self.context
                                .DrawIndexed(cmds[o + 2], cmds[o + 1], 0);
                        }
                        CMD_GRADIENT => {
                            let mat = cmds[o + 3] as usize;
                            if mat >= scene.grad_count {
                                continue;
                            }
                            let gp = mat * GRAD_STRIDE;
                            if gp + 7 >= scene.grad_params.len() {
                                continue;
                            }
                            let Some(view) = self.ramp_view.clone() else {
                                continue;
                            };
                            gradient.m = [
                                scene.grad_params[gp] as f32,
                                scene.grad_params[gp + 1] as f32,
                                scene.grad_params[gp + 2] as f32,
                                scene.grad_params[gp + 3] as f32,
                            ];
                            gradient.t = [
                                scene.grad_params[gp + 4] as f32,
                                scene.grad_params[gp + 5] as f32,
                            ];
                            gradient.ramp_v =
                                (mat as f32 + 0.5) / scene.grad_count as f32;
                            gradient.linear = scene.grad_params[gp + 6];
                            gradient.mode = 1;
                            self.context.UpdateSubresource(
                                &gradient_cb,
                                0,
                                None,
                                &gradient as *const GradientConstants as *const c_void,
                                0,
                                0,
                            );
                            let views = [Some(view)];
                            self.context.PSSetShaderResources(0, Some(&views));
                            self.context
                                .DrawIndexed(cmds[o + 2], cmds[o + 1], 0);
                        }
                        CMD_CLIP_PUSH => {
                            let start = cmds[o + 1] as usize;
                            let Some(&first) = scene.indices.get(start) else { continue };
                            let Some(&last) = scene.indices.get(start + 2) else { continue };
                            let Some(&p0) = scene.vertices.get(first as usize) else { continue };
                            let Some(&p2) = scene.vertices.get(last as usize) else { continue };
                            let sx = output_width as f32 / vw.max(1) as f32;
                            let sy = output_height as f32 / vh.max(1) as f32;
                            let mut rect = RECT {
                                left: (p0.x * sx).floor() as i32,
                                top: (p0.y * sy).floor() as i32,
                                right: (p2.x * sx).ceil() as i32,
                                bottom: (p2.y * sy).ceil() as i32,
                            };
                            rect.left = rect.left.clamp(0, output_width as i32);
                            rect.top = rect.top.clamp(0, output_height as i32);
                            rect.right = rect.right.clamp(0, output_width as i32);
                            rect.bottom = rect.bottom.clamp(0, output_height as i32);
                            let parent = *scissor_stack.last().unwrap();
                            rect.left = rect.left.max(parent.left);
                            rect.top = rect.top.max(parent.top);
                            rect.right = rect.right.min(parent.right);
                            rect.bottom = rect.bottom.min(parent.bottom);
                            if rect.right < rect.left {
                                rect.right = rect.left;
                            }
                            if rect.bottom < rect.top {
                                rect.bottom = rect.top;
                            }
                            scissor_stack.push(rect);
                            self.context.RSSetScissorRects(Some(&[rect]));
                        }
                        CMD_CLIP_POP => {
                            if scissor_stack.len() > 1 {
                                scissor_stack.pop();
                            }
                            let rect = *scissor_stack.last().unwrap();
                            self.context.RSSetScissorRects(Some(&[rect]));
                        }
                        _ => {
                            // Bitmap and filtered-layer commands are not used
                            // by the typed Flex skins yet.
                        }
                    }
                }
            }

            if self.sample_count > 1 {
                let dst = self
                    .back_buffer
                    .as_ref()
                    .ok_or_else(|| "no back buffer".to_string())?;
                let src = self
                    .msaa_tex
                    .as_ref()
                    .ok_or_else(|| "no MSAA texture".to_string())?;
                self.context.ResolveSubresource(
                    dst,
                    0,
                    src,
                    0,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                );
            }

            self.swap_chain
                .Present(1, DXGI_PRESENT(0))
                .ok()
                .map_err(|e| format!("IDXGISwapChain::Present: {e}"))?;
        }
        Ok(())
    }
}

fn make_targets(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain,
    sample_count: u32,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, Option<ID3D11Texture2D>, ID3D11RenderTargetView), String> {
    unsafe {
        let back_buffer: ID3D11Texture2D = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("GetBuffer: {e}"))?;
        let (msaa_tex, target) = if sample_count > 1 {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: sample_count, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tex: Option<ID3D11Texture2D> = None;
            device
                .CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("CreateTexture2D(MSAA): {e}"))?;
            let tex = tex.ok_or_else(|| "no MSAA texture".to_string())?;
            (Some(tex), true)
        } else {
            (None, false)
        };
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        if let Some(tex) = msaa_tex.as_ref() {
            device
                .CreateRenderTargetView(tex, None, Some(&mut rtv))
                .map_err(|e| format!("CreateRenderTargetView(MSAA): {e}"))?;
        } else {
            let _ = target;
            device
                .CreateRenderTargetView(&back_buffer, None, Some(&mut rtv))
                .map_err(|e| format!("CreateRenderTargetView: {e}"))?;
        }
        let rtv = rtv.ok_or_else(|| "no render target view".to_string())?;
        Ok((back_buffer, msaa_tex, rtv))
    }
}

fn create_buffer<T>(
    device: &ID3D11Device,
    data: &[T],
    byte_width: usize,
    bind_flags: D3D11_BIND_FLAG,
) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: byte_width.max(16) as u32,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: bind_flags.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr() as *const c_void,
        SysMemPitch: 0,
        SysMemSlicePitch: 0,
    };
    let mut out: Option<ID3D11Buffer> = None;
    unsafe {
        device
            .CreateBuffer(&desc, Some(&init), Some(&mut out))
            .map_err(|e| format!("CreateBuffer: {e}"))?;
    }
    out.ok_or_else(|| "no buffer".to_string())
}

fn create_mutable_buffer<T>(
    device: &ID3D11Device,
    data: &[T],
    byte_width: usize,
    bind_flags: D3D11_BIND_FLAG,
) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: byte_width.max(16) as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind_flags.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr() as *const c_void,
        SysMemPitch: 0,
        SysMemSlicePitch: 0,
    };
    let mut out: Option<ID3D11Buffer> = None;
    unsafe {
        device
            .CreateBuffer(&desc, Some(&init), Some(&mut out))
            .map_err(|e| format!("CreateBuffer: {e}"))?;
    }
    out.ok_or_else(|| "no mutable buffer".to_string())
}

fn make_ramp_texture(
    device: &ID3D11Device,
    ramps: &[u8],
    count: usize,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView), String> {
    let count = count.max(1);
    let mut data = ramps.to_vec();
    data.resize(count * RAMP_BYTES, 0);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 257,
        Height: count as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr() as *const c_void,
        SysMemPitch: (257 * 4) as u32,
        SysMemSlicePitch: 0,
    };
    let mut tex: Option<ID3D11Texture2D> = None;
    unsafe {
        device
            .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
            .map_err(|e| format!("CreateTexture2D(ramp): {e}"))?;
    }
    let tex = tex.ok_or_else(|| "no ramp texture".to_string())?;
    let mut view: Option<ID3D11ShaderResourceView> = None;
    unsafe {
        device
            .CreateShaderResourceView(&tex, None, Some(&mut view))
            .map_err(|e| format!("CreateShaderResourceView(ramp): {e}"))?;
    }
    let view = view.ok_or_else(|| "no ramp shader resource view".to_string())?;
    Ok((tex, view))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_constants_match_d3d11_cbuffer_alignment() {
        assert_eq!(std::mem::size_of::<GradientConstants>(), 64);
        assert_eq!(std::mem::size_of::<GradientConstants>() % 16, 0);
    }

    #[test]
    fn gradient_pixel_shader_compiles() {
        compile_shader(PS_SRC, b"ps_main\0", b"ps_4_0\0").unwrap();
    }
}
