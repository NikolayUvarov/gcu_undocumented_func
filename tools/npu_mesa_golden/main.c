/* MIND 178-DRV-0155: Mesa's own v8 coefficient stream and NN descriptor for the first job, as hex golden vectors. */
static void dump(const char *name, const uint8_t *p, size_t n) {
   printf("%s %zu\n", name, n);
   for (size_t i = 0; i < n; i++) printf("%02x%s", p[i], (i % 32 == 31 || i + 1 == n) ? "\n" : "");
}
int main(void) {
   struct etna_core_info npu = { .customer_id = 0x1000003b, .float_post_mult = true,
      .npu = { .nn_core_count = 8, .nn_mad_per_core = 64, .tp_core_count = 0, .on_chip_sram_size = 0x80000,
               .nn_zrl_bits = 8, .nn_input_buffer_depth = 9, .nn_accum_buffer_depth = 32 } };
   struct etna_screen screen = { .specs = { .nn_core_version = 8 }, .npu = &npu };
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
   struct pipe_resource in = { calloc(1, sizeof(struct etna_bo)) }, out = { calloc(1, sizeof(struct etna_bo)) };
   in.bo->va = 0x40003000; out.bo->va = 0x40004000;
   struct etna_ml_subgraph g = { .screen = &screen, .resources = { &in, &out }, .offsets = { 0, 0 } };
   unsigned tx, ty, sb = etna_ml_calculate_tiling_v8(&screen, &op, &tx, &ty);
   printf("tiling %u %u superblocks %u\n", tx, ty, sb);
   unsigned cache;
   next_va = 0x40002000;
   struct etna_bo *coef = etna_ml_create_coeffs_v8(&g, &op, &cache);
   printf("coef_cache_size %u bo_size %zu\n", cache, coef->size);
   dump("coefficients", coef->map, cache);
   next_va = 0x40001000;
   struct etna_bo *nn = create_nn_config(&g, &op, coef, cache);
   dump("descriptor", nn->map, sizeof(struct etna_nn_params));
   printf("header_offsets symbol_map %zu stream_size %zu\n", offsetof(struct etna_nn_header_v8, symbol_map), offsetof(struct etna_nn_header_v8, stream_size));
   return 0;
}
