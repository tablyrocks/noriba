#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
};

// Reads clip-space positions from a vertex buffer instead of a hardcoded
// array (spike-02's approach), because spike-06 needs a different geometry
// per frame at runtime: a small quad sized to exactly 100x100 pixels of the
// current drawable, recomputed every "partial blue" frame in main.rs so it
// stays visually 100x100 across window resizes / Retina scale changes. The
// caller always uploads a 4-vertex triangle strip (bottom-left, bottom-right,
// top-left, top-right), so this shader itself has no knowledge of what
// shape it is drawing.
vertex VertexOut vertex_main(uint vertex_id [[vertex_id]],
                              constant float2 *positions [[buffer(0)]]) {
    VertexOut out;
    out.position = float4(positions[vertex_id], 0.0, 1.0);
    return out;
}
