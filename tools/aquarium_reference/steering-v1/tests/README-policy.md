# Fish behaviour: CPU and A733 NPU

The same owned steering model runs on CPU or the Orange Pi 4 Pro's actual
VIPLite NPU. Both paths were measured on Ubuntu on 2026-12-10. This does not
establish an NPU driver or aquarium port in MIND Core.

## Behaviour and scope

The simulation selects exploration, remembered food and rest targets from
hunger, energy and neighbour state. A 16 → 64 → 64 → 3 MLP predicts steering
from goal, velocity, nearby fish, boundary avoidance and individual state.
Physics advances at 30 Hz and policy decisions at 10 Hz. Learned steering
imitates a synthetic controller; it is not reinforcement learning or online
learning. The initial measurements below used four remembered food landmarks.
The later feeding update renders a bounded pool of edible shrimp at those
sites, removes food at mouth contact and updates hunger/energy. See
`evidence/feeding-light-20261210/` for that version's tests and scene timings;
the model weights are unchanged. Soft avoidance does not guarantee collision-free bodies.

`models/steering-v1.npz` contains our weights, under the project's MIT licence.
`models/steering-v1.json` records training on 32,768 examples and a separate
8,192-example validation set. Validation MSE was 0.00166248 against the teacher;
that is a controller imitation metric, not a measure of intelligence.

```sh
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 .venv/bin/python tests/train_policy.py
```

Re-training replaces the CPU weights. Re-export and compile the matching NPU
graphs afterwards: the adapter rejects mismatched model or graph hashes.

## Paired measurement

Raw measurements and environment are in
[`evidence/intelligence-20261210/`](../evidence/intelligence-20261210/).
CPU affinity was Cortex-A76 core 6, one OpenBLAS thread, ondemand governor;
the policy run recorded 2.002 GHz and approximately 67–74 °C. Each engine
received the same eight changing input arrays, 16 warm-ups and 200 measured
calls per batch, with alternating execution order. The live renderer was
stopped during measurement and restored afterwards.

| Fish per decision | CPU median, ms | CPU p95, ms | NPU total median, ms | NPU total p95, ms |
| --- | ---: | ---: | ---: | ---: |
| 8 | 0.0487 | 0.0684 | 0.1814 | 0.3182 |
| 32 | 0.0666 | 0.0866 | 0.3177 | 0.4705 |
| 256 | 0.2423 | 0.2918 | 1.3998 | 1.6325 |
| 2048 | 1.8638 | 1.9356 | 9.6215 | 9.8223 |

CPU remains the default. For this small model NPU total latency is about
3.7–5.8 times greater. The live population limit remains 32; larger batches
are policy stress tests, not rendered fish counts. This does not predict the
relative speed of a larger network or a different accelerator.

Both measurements cover the Python call, validation and output production.
NPU total includes padding/packing, FP16 conversion, cache operations,
submit/wait and unpacking. Graph setup is separate (about 4.4–7.8 ms).
The report also gives the three native NPU phases; these must not replace
total latency when claiming acceleration.

Both outputs were checked against a float64 reference. The predeclared limits
were CPU maximum absolute error 1e-5 and NPU 0.025. Observed maxima were below
6.8e-7 and 0.001671 respectively. There is no CPU fallback in the NPU test or
live mode. FP16 can change long-running trajectories; identical scene frames
between CPU and NPU are not claimed.

## Reproduce the NPU graphs

Install optional `onnx==1.17.0` into the development environment, then:

```sh
.venv/bin/python tests/benchmark_policy.py --prepare --directory /tmp/a733-policy-cases
```

Use the external Allwinner SDK 2.0.10.2 and the compiler pattern in
[README-affine.md](README-affine.md#verified-compiler-command-pattern), replacing
`affine` with `steering`, for cases 8, 32, 256 and 2048. Use float mode and
`VIP9000NANODI_PID0X1000003B`. Inputs have 16 planar channels; independent fish
occupy spatial positions. The 2048 case uses a 32 × 64 grid: the SDK did not
produce an NBG for width 2048 despite exiting successfully. Check the nonempty
NBG output and numerical agreement on the board, not just compiler exit status.

Copy each `network_binary.nb` to `<case>/steering.nb` beside `manifest.json`.
Create `compiled.json` in that external directory with case strings as keys
and SHA-256 of their NBG files as values. Keep proprietary SDK files, headers,
runtime libraries and compiled graphs outside the source tree.

Build the original adapter against the board's installed VIPLite libraries:

```sh
cc -O3 -Wall -Wextra -Werror -fPIC -shared \
  -I/path/to/private/sdk/include src/policy_vip.c \
  -lNBGlinker -lVIPhal -o /path/to/a733-policy-cases/policy-vip.so

OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 taskset -c 6 \
  /home/un/ascii-lab-venv/bin/python tests/benchmark_policy.py \
  --directory /path/to/a733-policy-cases --samples 200 \
  --output /tmp/policy-comparison.json
```

`--cpu-only` explicitly records `npu_status: not_run`. The normal aquarium
needs neither ONNX nor the compiler. Set `npu-path` to the external compiled
directory before `~/bin/clownfish-monitor brain npu`. The live model uses a
32-fish graph with padding for smaller groups. Failed graph checks or execution
stop the NPU path instead of disguising the failure as CPU execution.

## Whole-scene costs and optimisation

The separate `benchmark_scene.py` runs 12 warm-ups and 100 frames of the same
seed and timestamps, at 258 × 72 characters. It measures unpaced scene
generation; HDMI drawing, flipping, network transfer and display FPS are
outside its scope. Median costs in milliseconds:

| Scene | Previous random goals | New CPU behaviour | New NPU behaviour |
| --- | ---: | ---: | ---: |
| hybrid, 8 fish | 47.67 | 54.67 | 58.39 |
| fish-eye, 8 fish | unavailable | 49.26 | 50.10 |
| hybrid, 32 fish | not measured | 143.06 | not measured |
| fish-eye, 32 fish | unavailable | 216.58 | not measured |

The new simulation costs time: it is not an overall speedup over random goals.
Profiling identifies fish mesh construction and posing as the largest cost,
followed by simulation, anemone geometry and light effects. Small steering
network calls are not the frame bottleneck. The detailed profile has profiler
overhead and is not a fair timing comparison with unprofiled runs.

Completely invisible resident fish now skip mesh construction while their
simulation continues. Tests compare all characters and colours with culling
disabled at several camera positions. In the measured 32-fish first-person
sample before the final reverse-view coral correction, this reduced mean
frame cost from 236.28 to 172.99 ms, and median from 235.05 to 216.39 ms;
benefit varies with heading. The final corrected view measured 173.53 ms mean
and 216.58 ms median. In the hybrid sample, most
residents were visible and there was no improvement. Eight fish is the
practical starting point on this board; 32 is a stress setting.

```sh
AQUARIUM_BRAIN=cpu OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 taskset -c 6 \
  .venv/bin/python tests/benchmark_scene.py --preset hybrid --fish 8 \
  --output /tmp/scene.json
```

Use `--profile /tmp/scene-profile.txt` for function-level attribution in a
separate run. `policy_inclusive_wall`, `resident_simulation_inclusive_wall`
and renderer stage timings overlap: do not add them as independent costs.
To measure the full display path, use the HDMI service's measured FPS and
render/transfer/draw/flip journal entries instead.

The installed hybrid scene with eight fish subsequently showed roughly
14–17 presented HDMI FPS on CPU and 13–16 on NPU during the captured portions.
These live runs were not synchronised paired replays. Use the fixed-seed
benchmarks above for comparisons. They are observations, not minimum FPS
guarantees; scene layout, heading, temperature and viewer load matter.
