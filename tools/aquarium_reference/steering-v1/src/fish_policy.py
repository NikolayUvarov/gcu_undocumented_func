"""One owned, trained steering model, with explicit CPU and VIPLite backends."""
import ctypes
import hashlib
import json
import os
from pathlib import Path
import time

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
MODEL = ROOT / 'models/steering-v1.npz'
FEATURES = 16


class CpuPolicy:
    name = 'cpu-mlp'

    def __init__(self, model=MODEL):
        self.model = Path(model)
        with np.load(self.model, allow_pickle=False) as values:
            self.weights = [np.ascontiguousarray(values[name], dtype=np.float32)
                            for name in ('w0', 'b0', 'w1', 'b1', 'w2', 'b2')]
        shapes = ((16, 64), (64,), (64, 64), (64,), (64, 3), (3,))
        if any(w.shape != shape or not np.isfinite(w).all() for w, shape in zip(self.weights, shapes)):
            raise ValueError('Unsupported steering model; expected finite 16/64/64/3 weights')
        self.sha256 = hashlib.sha256(self.model.read_bytes()).hexdigest()
        self.calls, self.seconds = 0, 0.

    def predict(self, features):
        features = validated(features)
        start = time.perf_counter()
        w0, b0, w1, b1, w2, b2 = self.weights
        out = np.maximum(features @ w0 + b0, 0)
        out = np.maximum(out @ w1 + b1, 0)
        out = out @ w2 + b2
        self.calls += 1; self.seconds += time.perf_counter() - start
        return out

    def close(self):
        pass


def validated(features):
    x = np.ascontiguousarray(features, dtype=np.float32)
    if x.ndim != 2 or x.shape[1] != FEATURES or not np.isfinite(x).all():
        raise ValueError('Steering input must be finite N x 16')
    return x


class NpuPolicy:
    name = 'npu-mlp'

    def __init__(self, directory, batch=32, library=None):
        self.batch = int(batch)
        if self.batch not in (8, 32, 256, 2048):
            raise ValueError('Unsupported NPU policy batch')
        self.directory = Path(directory)
        manifest = json.loads((self.directory / 'manifest.json').read_text())
        self.sha256 = hashlib.sha256(MODEL.read_bytes()).hexdigest()
        if manifest['model_sha256'] != self.sha256:
            raise ValueError('NPU graph does not match the current CPU steering model')
        graph = self.directory / str(self.batch) / 'steering.nb'
        hashes = json.loads((self.directory / 'compiled.json').read_text())
        if hashes[str(self.batch)] != hashlib.sha256(graph.read_bytes()).hexdigest():
            raise ValueError('NPU graph checksum mismatch')
        lib = ctypes.CDLL(str(library or self.directory / 'policy-vip.so'))
        lib.policy_open.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
        lib.policy_open.restype = ctypes.c_void_p
        lib.policy_close.argtypes = [ctypes.c_void_p]
        lib.policy_error.restype = ctypes.c_char_p
        lib.policy_run.argtypes = [ctypes.c_void_p] * 4
        lib.policy_run.restype = ctypes.c_int
        self.lib, self.handle = lib, lib.policy_open(os.fsencode(graph), self.batch)
        if not self.handle:
            raise RuntimeError(lib.policy_error().decode())
        self.input = np.zeros((self.batch, FEATURES), np.float32)
        self.output = np.zeros((self.batch, 3), np.float32)
        self.timings = np.zeros(3, np.float64)
        self.calls, self.seconds = 0, 0.

    def predict(self, features):
        x = validated(features)
        if len(x) > self.batch or not self.handle:
            raise ValueError('NPU policy capacity exceeded or context closed')
        start = time.perf_counter()
        self.input.fill(0); self.input[:len(x)] = x
        if self.lib.policy_run(self.handle, self.input.ctypes.data, self.output.ctypes.data, self.timings.ctypes.data):
            raise RuntimeError(self.lib.policy_error().decode())
        out = self.output[:len(x)].copy()
        if not np.isfinite(out).all():
            raise RuntimeError('NPU returned non-finite steering')
        self.calls += 1; self.seconds += time.perf_counter() - start
        return out

    def close(self):
        if self.handle:
            self.lib.policy_close(self.handle); self.handle = None


def load_policy(backend=None):
    saved = (ROOT / 'brain').read_text().strip() if (ROOT / 'brain').exists() else 'cpu'
    backend = backend or os.environ.get('AQUARIUM_BRAIN', saved)
    if backend == 'cpu':
        return CpuPolicy()
    if backend == 'npu':
        directory = os.environ.get('AQUARIUM_NPU_MODELS')
        if not directory and (ROOT / 'npu-path').exists(): directory = (ROOT / 'npu-path').read_text().strip()
        if not directory:
            raise ValueError('AQUARIUM_NPU_MODELS is required for npu; no CPU fallback')
        return NpuPolicy(directory)
    raise ValueError('AQUARIUM_BRAIN must be cpu or npu')
