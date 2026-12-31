#!/usr/bin/env python3
"""What TFLite's reference kernels give for raw pictures (96 x 96 grey bytes each, one after another): for the bounds of
tests/npu_net_host.rs (178-DRV-0183). Needs numpy and ai_edge_litert (run with 2.5.1), which nothing in the repository
installs. LiteRT refuses the file as published, whose biases name quantized dimension 3 where they have one dimension: the
copy it is given names dimension 0, and nothing else of it is changed.
Usage: logits.py person_detect.tflite pictures.raw [out.raw]: prints [no person, person] of the last layer and of the
softmax, and writes the four int8 a picture to `out.raw`."""
import struct
import sys

import numpy as np
from ai_edge_litert.interpreter import Interpreter, OpResolverType

model = bytearray(open(sys.argv[1], "rb").read())


def u32(at): return struct.unpack_from("<I", model, at)[0]


def field(table, n):
    vtable = table - struct.unpack_from("<i", model, table)[0]
    at = 4 + 2 * n
    offset = struct.unpack_from("<H", model, vtable + at)[0] if at < struct.unpack_from("<H", model, vtable)[0] else 0
    return table + offset if offset else 0


def tables(table, n):
    at = field(table, n)
    at += u32(at)
    return [at + 4 + 4 * i + u32(at + 4 + 4 * i) for i in range(u32(at))]


graph = tables(u32(0), 2)[0]
for tensor in tables(graph, 0):
    shape, quantization = field(tensor, 0), field(tensor, 4)
    if quantization and shape and u32(shape + u32(shape)) == 1:
        dimension = field(quantization + u32(quantization), 6)
        if dimension:
            struct.pack_into("<i", model, dimension, 0)

interpreter = Interpreter(model_content=bytes(model), experimental_op_resolver_type=OpResolverType.BUILTIN_REF, experimental_preserve_all_tensors=True)
interpreter.allocate_tensors()
pictures = np.fromfile(sys.argv[2], np.uint8).reshape(-1, 1, 96, 96, 1)
source, softmax = interpreter.get_input_details()[0]["index"], interpreter.get_output_details()[0]["index"]
last = next(d["index"] for d in interpreter.get_tensor_details() if list(d["shape"]) == [1, 1, 1, 2])
out = []
for picture in pictures:
    interpreter.set_tensor(source, (picture.astype(np.int16) - 128).astype(np.int8))
    interpreter.invoke()
    out.append(np.concatenate([interpreter.get_tensor(last).ravel(), interpreter.get_tensor(softmax).ravel()]))
    if len(pictures) < 20:
        print(out[-1].tolist())
if len(sys.argv) > 3:
    np.array(out, np.int8).tofile(sys.argv[3])
print(len(out), "pictures")
