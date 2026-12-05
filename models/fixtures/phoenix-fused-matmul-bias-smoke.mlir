// ZERO Phoenix fused matmul + elementwise smoke fixture.
// Deterministic compiler/dispatch fixture; NOT a trained model.
// Exercises BF16 x BF16 -> F32 matmul followed by F32 bias addition.
// Inputs: lhs [32,32] bf16, rhs [32,32] bf16, bias [32,32] f32.
// Output: scores [32,32] f32.
// Shape and graph follow the upstream pinned MatmulFullBias test template.

func.func @zero_fused_matmul_bias_fixture(
    %lhs: tensor<32x32xbf16>,
    %rhs: tensor<32x32xbf16>,
    %bias: tensor<32x32xf32>
) -> tensor<32x32xf32> {
  %zero = arith.constant 0.0 : f32
  %empty = tensor.empty() : tensor<32x32xf32>
  %init = linalg.fill ins(%zero : f32) outs(%empty : tensor<32x32xf32>) -> tensor<32x32xf32>
  %product = linalg.matmul
      ins(%lhs, %rhs : tensor<32x32xbf16>, tensor<32x32xbf16>)
      outs(%init : tensor<32x32xf32>) -> tensor<32x32xf32>
  %scores = linalg.generic {
      indexing_maps = [
        affine_map<(d0, d1) -> (d0, d1)>,
        affine_map<(d0, d1) -> (d0, d1)>,
        affine_map<(d0, d1) -> (d0, d1)>
      ],
      iterator_types = ["parallel", "parallel"]
    } ins(%product, %bias : tensor<32x32xf32>, tensor<32x32xf32>)
      outs(%empty : tensor<32x32xf32>) {
    ^bb0(%matmul_value: f32, %bias_value: f32, %unused: f32):
      %sum = arith.addf %matmul_value, %bias_value : f32
      linalg.yield %sum : f32
  } -> tensor<32x32xf32>
  return %scores : tensor<32x32xf32>
}
