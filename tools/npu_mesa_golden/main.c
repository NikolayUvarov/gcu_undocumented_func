/* MIND 178-DRV-0155: Mesa's own v8 coefficient streams and NN descriptors, as hex golden vectors: the first job, then
 * the shapes of 2026-12-16 (3x3 kernels with stride 1 and 2, padding, ReLU, 1x1 with more channels). */
static void dump(const char *name, const uint8_t *p, size_t n) {
   printf("%s %zu\n", name, n);
   for (size_t i = 0; i < n; i++) printf("%02x%s", p[i], (i % 32 == 31 || i + 1 == n) ? "\n" : "");
}
static struct etna_core_info npu = { .customer_id = 0x1000003b, .float_post_mult = true,
   .npu = { .nn_core_count = 8, .nn_mad_per_core = 64, .tp_core_count = 0, .on_chip_sram_size = 0x80000,
            .nn_zrl_bits = 8, .nn_input_buffer_depth = 9, .nn_accum_buffer_depth = 32 } };
static struct etna_screen screen = { .specs = { .nn_core_version = 8 }, .npu = &npu };
/* Encode one operation as Mesa's create_nn_config does, at the first job's addresses. */
static void encode(struct etna_operation *op) {
   struct pipe_resource in = { calloc(1, sizeof(struct etna_bo)) }, out = { calloc(1, sizeof(struct etna_bo)) };
   in.bo->va = 0x40003000; out.bo->va = 0x40004000;
   struct etna_ml_subgraph g = { .screen = &screen, .resources = { &in, &out }, .offsets = { 0, 0 } };
   unsigned tx, ty, sb = etna_ml_calculate_tiling_v8(&screen, op, &tx, &ty);
   printf("tiling %u %u superblocks %u\n", tx, ty, sb);
   unsigned cache;
   next_va = 0x40002000;
   struct etna_bo *coef = etna_ml_create_coeffs_v8(&g, op, &cache);
   printf("coef_cache_size %u bo_size %zu\n", cache, coef->size);
   dump("coefficients", coef->map, cache);
   next_va = 0x40001000;
   struct etna_bo *nn = create_nn_config(&g, op, coef, cache);
   dump("descriptor", nn->map, sizeof(struct etna_nn_params));
}
/* The shapes' weights, OHWI as TFLite stores them, and their quantization (tests/a733_npu_job_host.rs repeats both). */
static uint8_t shape_weight(unsigned i, unsigned oc) { return (uint8_t)((i * 29u + oc * 7u + 3u) % 251u); }
static void shape(const char *name, unsigned w, unsigned ic, unsigned oc, unsigned k, unsigned stride, bool pad, bool relu) {
   struct etna_ml_subgraph g = { .screen = &screen };
   struct etna_operation op = {0};
   unsigned n = oc * k * k * ic;
   uint8_t *weights = malloc(n);
   for (unsigned i = 0; i < n; i++) weights[i] = shape_weight(i, i / (k * k * ic));
   int32_t *bias = malloc(4 * oc);
   for (unsigned o = 0; o < oc; o++) bias[o] = (int32_t)o * 100 - 700;
   op.type = ETNA_JOB_TYPE_NN; op.pointwise = k == 1; op.stride = stride; op.padding_same = pad; op.relu = relu;
   op.input_tensors[0] = 0; op.output_tensors[0] = 1;
   op.input_width = op.input_height = w; op.input_channels = ic;
   op.output_width = op.output_height = stride == 1 ? (pad ? w : w - k + 1) : (pad ? (w + 1) / 2 : (w - k) / 2 + 1);
   op.output_channels = oc;
   op.input_zero_point = 128; op.input_scale = 0x1p-6f;
   op.weight_zero_point = 120; op.weight_scale = 0x1p-7f;
   op.output_zero_point = 100; op.output_scale = 0x1p-4f;
   op.weight_width = op.weight_height = k;
   op.weight_tensor = weights; op.weight_tensor_size = n;
   op.bias_tensor = (uint8_t *)bias; op.bias_tensor_size = 4 * oc;
   /* As etna_ml_lower_convolution: a stride becomes a stride-1 job (transposing too), else the weights are transposed. */
   if (stride > 1) strided_to_normal(&g, &op); else if (ic > 1) transpose(&g, &op);
   printf("shape %s\n", name);
   printf("lowered %u %u %u %u %u\n", op.input_width, op.input_channels, op.weight_width, op.output_width, op.output_channels);
   dump("weights", op.weight_tensor, op.weight_tensor_size);
   encode(&op);
}
int main(void) {
   uint8_t weights[9] = { 190, 39, 84, 53, 255, 70, 0, 17, 134 };
   int32_t bias[3] = { 5741, -10046, 143520 };
   struct etna_operation op = {0};
   op.type = ETNA_JOB_TYPE_NN; op.pointwise = true; op.stride = 1;
   op.input_tensors[0] = 0; op.output_tensors[0] = 1;
   op.input_width = op.input_height = 32; op.input_channels = 3;
   op.output_width = op.output_height = 32; op.output_channels = 3;
   op.input_zero_point = 177; op.input_scale = 0x1.a31d5ap-8f;
   op.weight_zero_point = 53; op.weight_scale = 0x1.650380p-8f;
   op.output_zero_point = 29; op.output_scale = 0x1.811126p-6f;
   op.weight_width = op.weight_height = 1;
   op.weight_tensor = weights; op.weight_tensor_size = 9;
   op.bias_tensor = (uint8_t *)bias; op.bias_tensor_size = 12;
   printf("shape first-job\n");
   encode(&op);
   printf("header_offsets symbol_map %zu stream_size %zu\n", offsetof(struct etna_nn_header_v8, symbol_map), offsetof(struct etna_nn_header_v8, stream_size));
   shape("k3s1-valid-3-16", 16, 3, 16, 3, 1, false, false);
   shape("k3s1-same-16-16-relu", 16, 16, 16, 3, 1, true, true);
   shape("k1-3-16", 16, 3, 16, 1, 1, false, false);
   shape("k1-16-16", 16, 16, 16, 1, 1, false, false);
   shape("k3s2-same-3-16", 32, 3, 16, 3, 2, true, false);
   return 0;
}
