/* MIND 178-DRV-0158: the stand-ins galcore's PPU flop reset needs to run on a host: its types and macros, video memory
 * as four static buffers at made-up device addresses, and the feature database's two fields it reads. */
#include <stdio.h>
#include <stdint.h>
#include <string.h>
typedef int gceSTATUS; typedef uint32_t gctUINT32; typedef uint32_t *gctUINT32_PTR; typedef uint8_t gctUINT8; typedef uint8_t *gctUINT8_PTR;
typedef void *gctPOINTER; typedef uint64_t gctADDRESS; typedef size_t gctSIZE_T; typedef unsigned gctUINT; typedef int gctBOOL; typedef int gcePOOL;
typedef void *gckVIDMEM_NODE; typedef void *gckKERNEL;
typedef struct { gctUINT32 NumShaderCores, SH_END_OF_BB; } gcsFEATURE_DATABASE;
typedef struct { void *kernel; void *os; int wlFE; void *featureDatabase; } *gckHARDWARE;
typedef struct { gckVIDMEM_NODE bufVidMem; gctSIZE_T bufVidMemBytes; gctADDRESS address; gctPOINTER logical; gctSIZE_T bytes; } gcsFUNCTION_EXECUTION_DATA;
typedef struct { gckVIDMEM_NODE funcVidMem; gctSIZE_T funcVidMemBytes; gctPOINTER logical; gctADDRESS address; gctUINT32 bytes; gctADDRESS endAddress; gctUINT8_PTR endLogical; } gcsFUNCTION_COMMAND, *gcsFUNCTION_COMMAND_PTR;
#define IN
#define OUT
#define gcvSTATUS_OK 0
#define gcvSTATUS_INVALID_ARGUMENT -1
#define gcvNULL 0
#define gcvFALSE 0
#define gcvTRUE 1
#define gcmSIZEOF(x) sizeof(x)
#define gcmkONERROR(f) do { status = (f); if (status) goto OnError; } while (0)
#define gcmkVERIFY_OK(f) (f)
#define gcmkASSERT(x)
#define gcmkSAFECASTVA(a, b) a = (gctUINT32)(b)
#define gcvVIDMEM_TYPE_COMMAND 1
#define gcvVIDMEM_TYPE_BITMAP 2
#define GCREG_SH_INSTRUCTION_TYPE_INVALID 0xFFFFFFFF
#define MAX_PPU_INSTRUCTION_COUNT 16
#define MAX_PPU_COMMAND_NUM 128
#define PPU_IMAGE_DATA 0x01010101
#define gcvFEATURE_HALTI5 5
static int gckHARDWARE_IsFeatureAvailable(gckHARDWARE h, int f) { return 1; }
static uint32_t mem[4][512]; static int nmem;
static gceSTATUS _AllocateVideoMemory(gckKERNEL k, int type, gctUINT32 f, gcePOOL *p, gctSIZE_T *bytes, gckVIDMEM_NODE *node, gctPOINTER *logical, gctADDRESS *addr) { *node = mem[nmem]; *logical = mem[nmem]; *addr = 0x40000000 + 0x1000 * nmem; nmem++; return 0; }
static gceSTATUS _FreeVideoMemory(gckKERNEL k, gckVIDMEM_NODE n) { return 0; }
static gceSTATUS gckVIDMEM_NODE_CleanCache(gckKERNEL k, gckVIDMEM_NODE n, int o, gctPOINTER l, gctSIZE_T b) { return 0; }
static gceSTATUS gckWLFE_End(gckHARDWARE h, gctPOINTER l, gctADDRESS a, gctUINT32 *b) { *b = 0; return 0; }
