// The window's mirror of the headset (`mirror.rs`): the right eye's
// picture, filtered down to the window's size.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var eye: texture_2d<f32>;
@group(0) @binding(1) var eye_sampler: sampler;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    return vec4(textureSample(eye, eye_sampler, in.uv).rgb, 1.0);
}
