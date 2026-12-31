/* MIND 178-DRV-0155: Mesa's own v8 coefficient streams and NN descriptors, as hex golden vectors: the first job, then
 * the shapes of 2026-12-16 (3x3 kernels with stride 1 and 2, padding, ReLU, 1x1 with more channels). */
/* With `digest` (the layers of real size) a dump is its FNV-1a hash, 64 bits, instead of its bytes. */
static bool digest;
static void dump(const char *name, const uint8_t *p, size_t n) {
   if (digest) {
      uint64_t h = 0xcbf29ce484222325u;
      for (size_t i = 0; i < n; i++) h = (h ^ p[i]) * 0x100000001b3u;
      printf("%s %zu %016" PRIx64 "\n", name, n, h);
      return;
   }
   printf("%s %zu\n", name, n);
   for (size_t i = 0; i < n; i++) printf("%02x%s", p[i], (i % 32 == 31 || i + 1 == n) ? "\n" : "");
}
static struct etna_core_info npu = { .customer_id = 0x1000003b, .float_post_mult = true, .native_stride_two = true,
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
/* depthwise: weights [1][ky][kx][oc] as TFLite stores them; per_channel: scales (1 + oc % 4) / 256 and zero points
 * 113 + oc % 7 per output channel, requantized as Mesa does for a core without per-channel scales. */
static void shape(const char *name, unsigned w, unsigned ic, unsigned oc, unsigned k, unsigned stride, bool pad, bool relu, bool depthwise, bool per_channel) {
   struct etna_ml_subgraph g = { .screen = &screen };
   struct etna_operation op = {0};
   printf("shape %s\n", name);
   unsigned n = depthwise ? k * k * oc : oc * k * k * ic;
   uint8_t *weights = malloc(n);
   for (unsigned i = 0; i < n; i++) weights[i] = shape_weight(i, depthwise ? i % oc : i / (k * k * ic));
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
   op.depthwise = depthwise;
   struct pipe_tensor in = { .dims = { 1, w, w, ic } };
   struct pipe_tensor *ins[1] = { &in };
   struct pipe_ml_operation user = { .input_tensors = ins, .conv = { .depthwise = depthwise, .pointwise = k == 1, .stride_x = stride, .padding_bottom = pad } };
   op.pooling_first_pixel = calc_pooling_first_pixel(&g, &user);
   /* As etna_ml_lower_convolution: a depthwise kernel reordered, a stride becomes a stride-1 job (transposing too) but
    * for the core's own depthwise one, else the weights are transposed; then per-channel weights requantized to one scale. */
   if (depthwise && oc > 1) reorder_for_hw_depthwise(&g, &op);
   if (stride > 1 && !op.pooling_first_pixel) strided_to_normal(&g, &op); else if (ic > 1) transpose(&g, &op);
   if (per_channel) {
      float *scales = malloc(4 * oc), *bias_scales = malloc(4 * oc);
      int *zeros = malloc(sizeof(int) * oc);
      for (unsigned o = 0; o < oc; o++) { scales[o] = (float)(1 + o % 4) / 256.0f; zeros[o] = 113 + o % 7; bias_scales[o] = op.input_scale * scales[o]; }
      struct pipe_tensor wt = { scales, zeros }, bt = { bias_scales, NULL };
      struct pipe_ml_operation pop = { .conv = { .weight_tensor = &wt, .bias_tensor = &bt, .depthwise = depthwise } };
      float scale; uint8_t zero;
      calc_quantization(&g, &pop, &op, &scale, &zero);
      op.weight_scale = scale; op.weight_zero_point = zero;
      requantize_weights(&g, &pop, &op);
      requantize_bias(&g, &pop, &op);
      printf("requantized %08x %u\n", fui(scale), zero);
      dump("biases", op.bias_tensor, 4 * oc);
   }
   printf("lowered %u %u %u %u %u\n", op.input_width, op.input_channels, op.weight_width, op.output_width, op.output_channels);
   dump("weights", op.weight_tensor, op.weight_tensor_size);
   encode(&op);
}
/* An addition as etna_ml_lower_add_v8 lowers it: odd width, channels not a multiple of 3, so its plain form (a 1x1
 * job over both inputs' channels). Input scales 1/64 and 1/32, zero points 128 and 100; output 1/16, 90. */
static void addition(const char *name, unsigned w, unsigned c) {
   struct pipe_tensor a = { .dims = { 1, w, w, c }, .scale = 0x1p-6f, .zero_point = 128 }, b = { .dims = { 1, w, w, c }, .scale = 0x1p-5f, .zero_point = 100 };
   struct pipe_tensor o = { .dims = { 1, w, w, c }, .scale = 0x1p-4f, .zero_point = 90 };
   struct pipe_tensor *ins[2] = { &a, &b }, *outs[1] = { &o };
   struct pipe_ml_operation pop = { .type = PIPE_ML_OPERATION_TYPE_ADD, .input_tensors = ins, .output_tensors = outs };
   struct etna_ml_subgraph g = { .screen = &screen };
   struct etna_operation op = {0};
   printf("shape %s\n", name);
   etna_ml_lower_add_v8(&g, &pop, &op);
   op.input_tensors[0] = 0; op.output_tensors[0] = 1;
   printf("lowered %u %u %u %u %u\n", op.input_width, op.input_channels, op.weight_width, op.output_width, op.output_channels);
   printf("requantized %08x %u\n", fui(op.weight_scale), op.weight_zero_point);
   dump("biases", op.bias_tensor, 4 * op.output_channels);
   dump("weights", op.weight_tensor, op.weight_tensor_size);
   encode(&op);
}
/* A fully connected layer as etna_ml_lower_fully_connected lowers it: n inputs to m outputs, the shapes' weights and
 * quantization. */
static void fully_connected(const char *name, unsigned n, unsigned m) {
   uint8_t *w = malloc(n * m);
   for (unsigned i = 0; i < n * m; i++) w[i] = shape_weight(i, i / n);
   int32_t *b = malloc(4 * m);
   for (unsigned o = 0; o < m; o++) b[o] = (int32_t)o * 100 - 700;
   struct pipe_tensor in = { .dims = { 1, 1, 1, n }, .scale = 0x1p-6f, .zero_point = 128 }, out = { .dims = { 1, 1, 1, m }, .scale = 0x1p-4f, .zero_point = 100 };
   struct pipe_tensor wt = { .dims = { m, 1, 1, n }, .scale = 0x1p-7f, .zero_point = 120, .data = w }, bt = { .dims = { m, 1, 1, 1 }, .data = b };
   struct pipe_tensor *ins[1] = { &in }, *outs[1] = { &out };
   struct pipe_ml_operation pop = { .type = PIPE_ML_OPERATION_TYPE_FULLY_CONNECTED, .input_tensors = ins, .output_tensors = outs, .conv = { .weight_tensor = &wt, .bias_tensor = &bt } };
   struct etna_ml_subgraph g = { .screen = &screen };
   struct etna_operation op = {0};
   printf("shape %s\n", name);
   etna_ml_lower_fully_connected(&g, &pop, &op);
   op.input_tensors[0] = 0; op.output_tensors[0] = 1;
   printf("lowered %u %u %u %u %u\n", op.input_width, op.input_channels, op.weight_width, op.output_width, op.output_channels);
   dump("weights", op.weight_tensor, op.weight_tensor_size);
   encode(&op);
}
/* Layers of real size (2026-12-30), then those of a MobileNetV1 0.25 on 96x96 (178-DRV-0183): `golden large`. */
static int large(void) {
   digest = true;
   shape("k3s1-same-32-64-relu", 64, 32, 64, 3, 1, true, true, false, false);
   shape("k1-64-64", 64, 64, 64, 1, 1, false, false, false, false);
   shape("dw3-same-64", 64, 64, 64, 3, 1, true, false, true, false);
   shape("k3s2-same-16-64", 64, 16, 64, 3, 2, true, true, false, false);
   shape("k5s1-same-16-32", 64, 16, 32, 5, 1, true, false, false, false);
   shape("k3s1-valid-3-64", 64, 3, 64, 3, 1, false, false, false, false);
   shape("k3s2-same-1-8-relu", 96, 1, 8, 3, 2, true, true, false, false);
   shape("dw3-same-8-relu", 48, 8, 8, 3, 1, true, true, true, false);
   shape("k1-8-16-relu", 48, 8, 16, 1, 1, false, true, false, false);
   shape("dw3s2-same-16-relu", 48, 16, 16, 3, 2, true, true, true, false);
   shape("dw3s2-same-32-relu", 24, 32, 32, 3, 2, true, true, true, false);
   shape("dw3s2-same-64-relu", 12, 64, 64, 3, 2, true, true, true, false);
   shape("k1-64-128-relu", 6, 64, 128, 1, 1, false, true, false, false);
   shape("dw3-same-128-relu", 6, 128, 128, 3, 1, true, true, true, false);
   shape("k1-128-128-relu", 6, 128, 128, 1, 1, false, true, false, false);
   shape("dw3s2-same-128-relu", 6, 128, 128, 3, 2, true, true, true, false);
   shape("k1-128-256-relu", 3, 128, 256, 1, 1, false, true, false, false);
   shape("dw3-same-256-relu", 3, 256, 256, 3, 1, true, true, true, false);
   shape("k1-256-256-relu", 3, 256, 256, 1, 1, false, true, false, false);
   shape("k3s1-same-16-16-wide", 96, 16, 16, 3, 1, true, false, false, false);
   shape("dw3s2-same-16-wide", 128, 16, 16, 3, 2, true, false, true, false);
   shape("dw3s2-valid-60", 33, 60, 60, 3, 2, false, false, true, false);
   return 0;
}
int main(int argc, char **argv) {
   if (argc > 1 && !strcmp(argv[1], "large")) return large();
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
   shape("k3s1-valid-3-16", 16, 3, 16, 3, 1, false, false, false, false);
   shape("k3s1-same-16-16-relu", 16, 16, 16, 3, 1, true, true, false, false);
   shape("k1-3-16", 16, 3, 16, 1, 1, false, false, false, false);
   shape("k1-16-16", 16, 16, 16, 1, 1, false, false, false, false);
   shape("k3s2-same-3-16", 32, 3, 16, 3, 2, true, false, false, false);
   shape("dw3-same-16", 16, 16, 16, 3, 1, true, false, true, false);
   shape("dw3-valid-12", 16, 12, 12, 3, 1, false, false, true, false);
   shape("k3s1-same-3-8-per-channel", 16, 3, 8, 3, 1, true, false, false, true);
   shape("dw3s2-same-16", 16, 16, 16, 3, 2, true, false, true, false);
   shape("dw3s2-valid-12-relu", 17, 12, 12, 3, 2, false, true, true, false);
   addition("add-15x15x4", 15, 4);
   fully_connected("fc-256-16", 256, 16);
   return 0;
}
