/* MIND 178-DRV-0155: stand-ins for the Mesa types and helpers the extracted NN v8 code uses (our own code). */
#include <stddef.h>
#include <assert.h>
#include <math.h>
#include <float.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define DIV_ROUND_UP(a, b) (((a) + (b) - 1) / (b))
#define MIN2(a, b) ((a) < (b) ? (a) : (b))
#define MAX2(a, b) ((a) > (b) ? (a) : (b))
#define SWAP(a, b) do { __typeof__(a) t_ = (a); (a) = (b); (b) = t_; } while (0)
#define ML_DBG(...) do {} while (0)
#define DRM_ETNA_PREP_WRITE 0
#define ETNA_RELOC_READ 0
static inline unsigned align(unsigned v, unsigned a) { return (v + a - 1) / a * a; }
static inline unsigned util_logbase2(unsigned v) { return v ? 31 - __builtin_clz(v) : 0; }
static inline uint32_t fui(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
struct list_head { void *a, *b; };
enum etna_job_type { ETNA_JOB_TYPE_NN, ETNA_JOB_TYPE_TP };
enum etna_ml_tp_type { ETNA_ML_TP_TRANSPOSE };
#define MAX_TENSORS 10
struct etna_core_npu_info { unsigned nn_core_count, nn_mad_per_core, tp_core_count, on_chip_sram_size, axi_sram_size, nn_zrl_bits, nn_input_buffer_depth, nn_accum_buffer_depth; };
struct etna_core_info { uint32_t customer_id; struct etna_core_npu_info npu; bool float_post_mult, native_stride_two; };
enum etna_feature { ETNA_FEATURE_NN_FLOAT_POST_MULT, ETNA_FEATURE_NN_NATIVE_STRIDE_TWO };
static inline bool etna_core_has_feature(const struct etna_core_info *i, enum etna_feature f) { return f == ETNA_FEATURE_NN_FLOAT_POST_MULT ? i->float_post_mult : i->native_stride_two; }
struct etna_specs { unsigned nn_core_version; };
struct etna_screen { struct etna_specs specs; struct etna_core_info *npu; };
static inline struct etna_core_info *etna_gpu_get_core_info(struct etna_core_info *npu) { return npu; }
static inline struct etna_core_npu_info *etna_ml_get_core_info(struct etna_screen *s) { return &s->npu->npu; }
struct etna_bo { uint8_t *map; uint32_t va; size_t size; };
static uint32_t next_va;
static inline struct etna_bo *etna_ml_create_bo(struct etna_screen *s, size_t size) {
   struct etna_bo *bo = calloc(1, sizeof(*bo)); bo->map = calloc(1, size); bo->size = size; bo->va = next_va; return bo; }
static inline void *etna_bo_map(struct etna_bo *bo) { return bo->map; }
static inline uint32_t etna_bo_gpu_va(struct etna_bo *bo) { return bo->va; }
static inline void etna_bo_cpu_prep(struct etna_bo *bo, int f) {}
static inline void etna_bo_cpu_fini(struct etna_bo *bo) {}
struct pipe_resource { struct etna_bo *bo; };
struct etna_resource { struct etna_bo *bo; };
static inline struct etna_resource *etna_buffer_resource(struct pipe_resource *r) { return (struct etna_resource *)r; }
struct etna_ml_subgraph { struct etna_screen *screen; struct pipe_resource *resources[4]; unsigned offsets[4]; };
static inline struct pipe_resource *etna_ml_get_resource(struct etna_ml_subgraph *g, unsigned idx) { return g->resources[idx]; }
static inline unsigned etna_ml_get_offset(struct etna_ml_subgraph *g, unsigned idx) { return g->offsets[idx]; }
static inline void etna_ml_calc_addition_sizes(unsigned *a, unsigned *b, unsigned *c, unsigned *d, unsigned *e, unsigned *f) { abort(); }
static inline unsigned etna_ml_calculate_tiling_v7(struct etna_screen *s, const void *o, unsigned *x, unsigned *y) { abort(); }
/* Mesa's pipe_tensor and pipe_ml_operation, only the fields the extracted code reads. */
struct pipe_tensor { float *scales; int *zero_points; unsigned dims[4]; float scale; int zero_point; bool is_signed; void *data; };
enum { PIPE_ML_OPERATION_TYPE_ADD, PIPE_ML_OPERATION_TYPE_SUBTRACT, PIPE_ML_OPERATION_TYPE_FULLY_CONNECTED };
struct pipe_ml_operation { int type; struct pipe_tensor **input_tensors, **output_tensors; struct { struct pipe_tensor *weight_tensor, *bias_tensor; bool depthwise, pointwise; unsigned stride_x, padding_top, padding_bottom, padding_left, padding_right; } conv; };
