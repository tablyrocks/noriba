#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
};

// Emits a centered red rectangle covering the middle half of clip space.
//
// Adaptation vs. the plan's Step 2 skeleton (which drew a 3-vertex fullscreen
// triangle): pass condition (1) asks for a rectangle, not a triangle, so this
// shader instead bakes a 4-vertex triangle strip. `main.rs` draws it via
// `MTLPrimitiveType::TriangleStrip` with `vertexCount: 4` (no vertex buffer
// bound) — the cleaner of the two options the task offered (2 triangles via
// 6 vertices would duplicate 2 of the 4 corners). Strip winding order is
// bottom-left, bottom-right, top-left, top-right so the two implied
// triangles (v0,v1,v2) and (v1,v2,v3) tile the full rectangle with no gap.
vertex VertexOut vertex_main(uint vertex_id [[vertex_id]]) {
    constexpr float2 positions[4] = {
        float2(-0.5, -0.5),
        float2( 0.5, -0.5),
        float2(-0.5,  0.5),
        float2( 0.5,  0.5),
    };
    VertexOut out;
    out.position = float4(positions[vertex_id], 0.0, 1.0);
    return out;
}
