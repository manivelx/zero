// Deterministic Phoenix dispatch fixture; NOT a trained ZERO command model.
// Input: one f32. Output: one i32 class ID.
// For input > 0.5 the NPU graph returns class 2; otherwise it returns class 8.
// The comparison and selection are inside a linalg.generic dispatch region.
func.func @zero_dispatch_fixture(%input: tensor<1xf32>) -> tensor<1xi32> {
  %empty = tensor.empty() : tensor<1xi32>
  %result = linalg.generic {
    indexing_maps = [
      affine_map<(d0) -> (d0)>,
      affine_map<(d0) -> (d0)>
    ],
    iterator_types = ["parallel"]
  } ins(%input : tensor<1xf32>) outs(%empty : tensor<1xi32>) {
  ^bb0(%value: f32, %unused: i32):
    %threshold = arith.constant 5.000000e-01 : f32
    %is_high = arith.cmpf ogt, %value, %threshold : f32
    %high_class = arith.constant 2 : i32
    %low_class = arith.constant 8 : i32
    %class_id = arith.select %is_high, %high_class, %low_class : i32
    linalg.yield %class_id : i32
  } -> tensor<1xi32>
  return %result : tensor<1xi32>
}
