#include <metal_stdlib>
using namespace metal;

// Solid red, per pass condition (1).
fragment float4 fragment_main() {
    return float4(1.0, 0.0, 0.0, 1.0);
}
