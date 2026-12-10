use std::num::NonZeroU64;
use std::sync::OnceLock;

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry,
    BindingType, BufferBindingType, Color, CommandEncoder, Device, LoadOp, Operations, Queue, RenderPass, RenderPassColorAttachment,
    RenderPassDescriptor, ShaderStages, StoreOp, TextureFormat,
};

use crate::graphics::passes::{BindGroupCount, ColorAttachmentCount, DepthAttachmentCount, RenderPassContext};
use crate::graphics::{AttachmentTexture, GlobalContext, GlobalUniforms};
use crate::loaders::TextureLoader;

/// The AO pass only needs the global uniform buffer. It deliberately does not
/// bind the shared global group: that group also carries the AO texture, and
/// binding the texture while rendering into the ping-pong AO target makes wgpu
/// count it as both a resource and a color target in the same usage scope.
pub(crate) struct AmbientOcclusionRenderPassContext {
    color_texture_format: TextureFormat,
    bind_group: BindGroup,
}

pub(crate) fn layout(device: &Device) -> &'static BindGroupLayout {
    static LAYOUT: OnceLock<BindGroupLayout> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("ambient occlusion uniforms"),
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(size_of::<GlobalUniforms>() as _),
                },
                count: None,
            }],
        })
    })
}

impl RenderPassContext<{ BindGroupCount::One }, { ColorAttachmentCount::One }, { DepthAttachmentCount::None }>
    for AmbientOcclusionRenderPassContext
{
    type PassData<'data> = &'data AttachmentTexture;

    fn new(device: &Device, _queue: &Queue, _texture_loader: &TextureLoader, global_context: &GlobalContext) -> Self {
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("ambient occlusion uniforms"),
            layout: layout(device),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: global_context.global_uniforms_buffer.as_entire_binding(),
            }],
        });

        Self {
            color_texture_format: TextureFormat::R8Unorm,
            bind_group,
        }
    }

    fn create_pass<'encoder>(
        &mut self,
        encoder: &'encoder mut CommandEncoder,
        _global_context: &GlobalContext,
        pass_data: Self::PassData<'_>,
    ) -> RenderPass<'encoder> {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("ambient occlusion render pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: pass_data.get_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::WHITE),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        pass.set_bind_group(0, &self.bind_group, &[]);
        pass
    }

    fn bind_group_layout(device: &Device) -> [&'static BindGroupLayout; 1] {
        [layout(device)]
    }

    fn color_attachment_formats(&self) -> [TextureFormat; 1] {
        [self.color_texture_format]
    }

    fn depth_attachment_output_format(&self) -> [TextureFormat; 0] {
        []
    }
}
