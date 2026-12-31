# The person detection model

- `person_detect.tflite`: MobileNetV1 with a width of 0.25 on 96 × 96 grey pictures, int8, two outputs (no person, person), trained on Visual Wake Words. From [tflite-micro](https://github.com/tensorflow/tflite-micro) at commit `0afb6241d6e1e08e2f09efc4db2ba9eda538794c`, `tensorflow/lite/micro/models/person_detect.tflite`, unchanged: 300568 bytes, SHA-256 `808cfdfc0cf3a6fa6f6fa26bfa379ea97c16d5db7334637766e39c3408502e9d`.
- `LICENSE`: that repository's licence, Apache-2.0.
- `logits.py`: what TFLite's reference kernels answer for raw pictures. The numbers of `PICTURE_LOGITS` in `tests/npu_stub/src/net.rs` are its output for the pictures drawn there (LiteRT 2.5.1; `tests/npu_net_host.rs`'s ignored test `pictures_to_a_file` writes them).

Used by `tests/npu_net_host.rs` and by the test client `tests/npu_stub` (178-DRV-0183). Not in any image of the system.
