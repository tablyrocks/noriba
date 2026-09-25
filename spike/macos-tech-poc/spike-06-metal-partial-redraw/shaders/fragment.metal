#include <metal_stdlib>
using namespace metal;

// Solid blue, used only for the "partial redraw" pass in main.rs: the
// center 100x100 quad drawn on top of whatever the preceding
// MTLBlitCommandEncoder copy preserved from the previous frame. There is no
// corresponding "fragment_red" here — the full-frame red background is
// produced directly by MTLLoadAction::Clear + a red clearColor in main.rs,
// with no render pass draw call needed for it at all (see
// `MetalView::encode_full_red`'s comment for why).
fragment float4 fragment_main() {
    return float4(0.0, 0.0, 1.0, 1.0);
}
