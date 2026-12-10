## Fish steering model and NPU bridge

`models/steering-v1.npz`, its synthetic teacher, training procedure and
`src/fish_brain.py` are original work distributed under this project's MIT
license. No third-party training data or model weights are used.
`src/policy_vip.c` is an original adapter using external VIPLite headers and
the board's installed libraries. Compiled NBG graphs and the private compiler
environment stay outside this source distribution.

The added unicornfish, moray and shrimp meshes (`src/creatures.py`) and the
world-space shaft adapter (`src/light_shafts.py`) are original project code
under MIT, not imported animal meshes or textures. They are stylisations;
no external reference model or proprietary artwork is bundled.
