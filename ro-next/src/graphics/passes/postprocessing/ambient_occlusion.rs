use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource,
    BindingType, ColorTargetState, Device, FragmentState, MultisampleState, PipelineCompilationOptions, PipelineLayoutDescriptor, PrimitiveState,
    Queue, RenderPass, ShaderStages, TextureSampleType, TextureViewDimension, VertexState, ColorWrites, RenderPipelineDescriptor,
};

use super::ambient_occlusion_context::layout;
use super::AmbientOcclusionRenderPassContext;
use crate::graphics::passes::{BindGroupCount, ColorAttachmentCount, DepthAttachmentCount, Drawer};
use crate::graphics::{Capabilities, GlobalContext, Msaa};
use crate::graphics::passes::RenderPassContext;
use crate::graphics::shader_compiler::ShaderCompiler;

const DRAWER_NAME: &str = "ambient occlusion";

pub(crate) struct AmbientOcclusionDrawer {
    pipeline: wgpu::RenderPipeline,
    depth_bind_group: BindGroup,
}

impl Drawer<{ BindGroupCount::One }, { ColorAttachmentCount::One }, { DepthAttachmentCount::None }> for AmbientOcclusionDrawer {
    type Context = AmbientOcclusionRenderPassContext;
    type DrawData<'data> = ();

    fn new(
        _capabilities: &Capabilities,
        device: &Device,
        _queue: &Queue,
        shader_compiler: &ShaderCompiler,
        global_context: &GlobalContext,
        render_pass_context: &Self::Context,
    ) -> Self {
        let shader_module = match global_context.msaa.multisampling_activated() {
            false => shader_compiler.create_shader_module("postprocessing", "ambient_occlusion"),
            true => shader_compiler.create_shader_module("postprocessing", "ambient_occlusion_msaa"),
        };

        let global_layout = layout(device);
        let depth_layout = Self::depth_bind_group_layout(device, global_context.msaa);

        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some(DRAWER_NAME),
            bind_group_layouts: &[Some(global_layout), Some(&depth_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(DRAWER_NAME),
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format: render_pass_context.color_attachment_formats()[0],
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            cache: None,
            multiview_mask: None,
        });

        let depth_bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("ambient occlusion depth"),
            layout: &depth_layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(global_context.forward_depth_texture.get_texture_view()),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(global_context.ambient_occlusion_texture.get_texture_view()),
                },
            ],
        });

        Self { pipeline, depth_bind_group }
    }

    fn draw(&mut self, pass: &mut RenderPass<'_>, _draw_data: Self::DrawData<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.depth_bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl AmbientOcclusionDrawer {
    fn depth_bind_group_layout(device: &Device, msaa: Msaa) -> BindGroupLayout {
        device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("ambient occlusion depth"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Depth,
                        view_dimension: TextureViewDimension::D2,
                        multisampled: msaa.multisampling_activated(),
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        })
    }
}
