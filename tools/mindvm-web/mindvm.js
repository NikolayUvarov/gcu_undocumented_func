// tools/mindvm-web/mindvm.js (105000-MVM-0006, RFC 002 §5.2):
// Zero-third-party-dependency MindVM + .mapp v1 WebAssembly runtime for standard browsers and Node.js.
// Enforces .mapp v1 ArtifactCID & RFC 8032 Ed25519 verification, MC-12.4 explicit version refusals,
// WASI prohibition (MV-N01), import allowlist (MV-N02), generational (generation << 32) | slot HostCapTable
// (MV-N05..N08), deterministic instruction fuel (MV-N09), memory page cap (MV-N10), call-depth cap (MV-N11),
// canonical quiet-NaN normalization (0x7fc00000 / 0x7ff8000000000000), path-traversal/:ro sandbox (MV-N12),
// 2D HTML5 <canvas> / P6 PPM UiCanvas, and byte-exact MIND-CKP format-4 + MRN-ST01 CAR v1 checkpoints.

const UTF8_DEC = new TextDecoder("utf-8", { fatal: true });
const UTF8_ENC = new TextEncoder();

export const ERR_INVALID = -1;
export const ERR_DENIED = -2;
export const ERR_NOT_FOUND = -3;
export const ERR_READ_ONLY = -4;
export const ERR_PATH_TRAVERSAL = -5;
export const ERR_TOO_LARGE = -6;
export const ERR_STATE = -7;
export const ERR_FENCED = -8;
export const ERR_IO = -9;

export const CANON_F32_NAN = 0x7fc00000;
export const CANON_F64_NAN = 0x7ff8000000000000n;

export class MindVmError extends Error {
  constructor(kind, code, message) {
    super(message);
    this.name = "MindVmError";
    this.kind = kind; // "MappError" | "VmError" | "StateError" | "LaunchError" | "VmTrap"
    this.code = code;
  }
}

// ============================================================================
// 1. First-Party SHA-256, SHA-512, and RFC 8032 Ed25519 Verifier (Zero Deps)
// ============================================================================

const SHA256_K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

export function sha256(data) {
  const msg = data instanceof Uint8Array ? data : new Uint8Array(data);
  const bitLen = BigInt(msg.length) * 8n;
  const padLen = ((msg.length + 9 + 63) & ~63);
  const buf = new Uint8Array(padLen);
  buf.set(msg);
  buf[msg.length] = 0x80;
  const dv = new DataView(buf.buffer);
  dv.setBigUint64(padLen - 8, bitLen, false);

  let h0 = 0x6a09e667, h1 = 0xbb67ae85, h2 = 0x3c6ef372, h3 = 0xa54ff53a;
  let h4 = 0x510e527f, h5 = 0x9b05688c, h6 = 0x1f83d9ab, h7 = 0x5be0cd19;
  const w = new Uint32Array(64);
  const rotr = (x, n) => (x >>> n) | (x << (32 - n));

  for (let off = 0; off < padLen; off += 64) {
    for (let i = 0; i < 16; i++) w[i] = dv.getUint32(off + i * 4, false);
    for (let i = 16; i < 64; i++) {
      const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3);
      const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0;
    }
    let a = h0, b = h1, c = h2, d = h3, e = h4, f = h5, g = h6, h = h7;
    for (let i = 0; i < 64; i++) {
      const S1 = rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25);
      const ch = (e & f) ^ (~e & g);
      const t1 = (h + S1 + ch + SHA256_K[i] + w[i]) >>> 0;
      const S0 = rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22);
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) >>> 0;
      h = g; g = f; f = e; e = (d + t1) >>> 0;
      d = c; c = b; b = a; a = (t1 + t2) >>> 0;
    }
    h0 = (h0 + a) >>> 0; h1 = (h1 + b) >>> 0; h2 = (h2 + c) >>> 0; h3 = (h3 + d) >>> 0;
    h4 = (h4 + e) >>> 0; h5 = (h5 + f) >>> 0; h6 = (h6 + g) >>> 0; h7 = (h7 + h) >>> 0;
  }

  const out = new Uint8Array(32);
  const odv = new DataView(out.buffer);
  [h0, h1, h2, h3, h4, h5, h6, h7].forEach((v, i) => odv.setUint32(i * 4, v, false));
  return out;
}

const SHA512_K = [
  0x428a2f98d728ae22n, 0x7137449123ef65cdn, 0xb5c0fbcfec4d3b2fn, 0xe9b5dba58189dbbcn,
  0x3956c25bf348b538n, 0x59f111f1b605d019n, 0x923f82a4af194f9bn, 0xab1c5ed5da6d8118n,
  0xd807aa98a3030242n, 0x12835b0145706fben, 0x243185be4ee4b28cn, 0x550c7dc3d5ffb4e2n,
  0x72be5d74f27b896fn, 0x80deb1fe3b1696b1n, 0x9bdc06a725c71235n, 0xc19bf174cf692694n,
  0xe49b69c19ef14ad2n, 0xefbe4786384f25e3n, 0x0fc19dc68b8cd5b5n, 0x240ca1cc77ac9c65n,
  0x2de92c6f592b0275n, 0x4a7484aa6ea6e483n, 0x5cb0a9dcbd41fbd4n, 0x76f988da831153b5n,
  0x983e5152ee66dfabn, 0xa831c66d2db43210n, 0xb00327c898fb213fn, 0xbf597fc7beef0ee4n,
  0xc6e00bf33da88fc2n, 0xd5a79147930aa725n, 0x06ca6351e003826fn, 0x142929670a0e6e70n,
  0x27b70a8546d22ffcn, 0x2e1b21385c26c926n, 0x4d2c6dfc5ac42aedn, 0x53380d139d95b3dfn,
  0x650a73548baf63den, 0x766a0abb3c77b2a8n, 0x81c2c92e47edaee6n, 0x92722c851482353bn,
  0xa2bfe8a14cf10364n, 0xa81a664bbc423001n, 0xc24b8b70d0f89791n, 0xc76c51a30654be30n,
  0xd192e819d6ef5218n, 0xd69906245565a910n, 0xf40e35855771202an, 0x106aa07032bbd1b8n,
  0x19a4c116b8d2d0c8n, 0x1e376c085141ab53n, 0x2748774cdf8eeb99n, 0x34b0bcb5e19b48a8n,
  0x391c0cb3c5c95a63n, 0x4ed8aa4ae3418acbn, 0x5b9cca4f7763e373n, 0x682e6ff3d6b2b8a3n,
  0x748f82ee5defb2fcn, 0x78a5636f43172f60n, 0x84c87814a1f0ab72n, 0x8cc702081a6439ecn,
  0x90befffa23631e28n, 0xa4506cebde82bde9n, 0xbef9a3f7b2c67915n, 0xc67178f2e372532bn,
  0xca273eceea26619cn, 0xd186b8c721c0c207n, 0xeada7dd6cde0eb1en, 0xf57d4f7fee6ed178n,
  0x06f067aa72176fban, 0x0a637dc5a2c898a6n, 0x113f9804bef90daen, 0x1b710b35131c471bn,
  0x28db77f523047d84n, 0x32caab7b40c72493n, 0x3c9ebe0a15c9bebcn, 0x431d67c49c100d4cn,
  0x4cc5d4becb3e42b6n, 0x597f299cfc657e2an, 0x5fcb6fab3ad6faecn, 0x6c44198c4a475817n,
];

function sha512(data) {
  const M64 = 0xffffffffffffffffn;
  const msg = data instanceof Uint8Array ? data : new Uint8Array(data);
  const bitLen = BigInt(msg.length) * 8n;
  const padLen = ((msg.length + 17 + 127) & ~127);
  const buf = new Uint8Array(padLen);
  buf.set(msg);
  buf[msg.length] = 0x80;
  const dv = new DataView(buf.buffer);
  dv.setBigUint64(padLen - 8, bitLen, false);

  let h0 = 0x6a09e667f3bcc908n, h1 = 0xbb67ae8584caa73bn, h2 = 0x3c6ef372fe94f82bn, h3 = 0xa54ff53a5f1d36f1n;
  let h4 = 0x510e527fade682d1n, h5 = 0x9b05688c2b3e6c1fn, h6 = 0x1f83d9abfb41bd6bn, h7 = 0x5be0cd19137e2179n;
  const w = new Array(80).fill(0n);
  const rotr64 = (x, n) => ((x >> n) | (x << (64n - n))) & M64;

  for (let off = 0; off < padLen; off += 128) {
    for (let i = 0; i < 16; i++) w[i] = dv.getBigUint64(off + i * 8, false);
    for (let i = 16; i < 80; i++) {
      const s0 = rotr64(w[i - 15], 1n) ^ rotr64(w[i - 15], 8n) ^ (w[i - 15] >> 7n);
      const s1 = rotr64(w[i - 2], 19n) ^ rotr64(w[i - 2], 61n) ^ (w[i - 2] >> 6n);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) & M64;
    }
    let a = h0, b = h1, c = h2, d = h3, e = h4, f = h5, g = h6, h = h7;
    for (let i = 0; i < 80; i++) {
      const S1 = rotr64(e, 14n) ^ rotr64(e, 18n) ^ rotr64(e, 41n);
      const ch = (e & f) ^ ((~e & M64) & g);
      const t1 = (h + S1 + ch + SHA512_K[i] + w[i]) & M64;
      const S0 = rotr64(a, 28n) ^ rotr64(a, 34n) ^ rotr64(a, 39n);
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) & M64;
      h = g; g = f; f = e; e = (d + t1) & M64;
      d = c; c = b; b = a; a = (t1 + t2) & M64;
    }
    h0 = (h0 + a) & M64; h1 = (h1 + b) & M64; h2 = (h2 + c) & M64; h3 = (h3 + d) & M64;
    h4 = (h4 + e) & M64; h5 = (h5 + f) & M64; h6 = (h6 + g) & M64; h7 = (h7 + h) & M64;
  }

  const out = new Uint8Array(64);
  const odv = new DataView(out.buffer);
  [h0, h1, h2, h3, h4, h5, h6, h7].forEach((v, i) => odv.setBigUint64(i * 8, v, false));
  return out;
}

const ED_P = (1n << 255n) - 19n;
const ED_L = (1n << 252n) + 27742317777372353535851937790883648493n;

function modP(x) {
  const r = x % ED_P;
  return r < 0n ? r + ED_P : r;
}

function modPowP(base, exp) {
  let r = 1n, b = modP(base), e = exp;
  while (e > 0n) {
    if (e & 1n) r = (r * b) % ED_P;
    b = (b * b) % ED_P;
    e >>= 1n;
  }
  return r;
}

const ED_D = modP(-121665n * modPowP(121666n, ED_P - 2n));
const ED_I = modPowP(2n, (ED_P - 1n) / 4n);

function edPointAdd(P, Q) {
  const [X1, Y1, Z1, T1] = P;
  const [X2, Y2, Z2, T2] = Q;
  const A = modP((Y1 - X1) * (Y2 - X2));
  const B = modP((Y1 + X1) * (Y2 + X2));
  const C = modP(2n * ED_D * T1 * T2);
  const D = modP(2n * Z1 * Z2);
  const E = modP(B - A);
  const F = modP(D - C);
  const G = modP(D + C);
  const H = modP(B + A);
  return [modP(E * F), modP(G * H), modP(F * G), modP(E * H)];
}

function edScalarMult(P, k) {
  let R = [0n, 1n, 1n, 0n];
  let Q = P;
  let n = k;
  while (n > 0n) {
    if (n & 1n) R = edPointAdd(R, Q);
    Q = edPointAdd(Q, Q);
    n >>= 1n;
  }
  return R;
}

function edDecodeLittle(bytes) {
  let v = 0n;
  for (let i = bytes.length - 1; i >= 0; i--) v = (v << 8n) | BigInt(bytes[i]);
  return v;
}

function edDecodePoint(enc) {
  if (enc.length !== 32) return null;
  const sign = (enc[31] >>> 7) & 1;
  const copy = new Uint8Array(enc);
  copy[31] &= 0x7f;
  const y = edDecodeLittle(copy);
  if (y >= ED_P) return null;
  const y2 = modP(y * y);
  const u = modP(y2 - 1n);
  const v = modP(ED_D * y2 + 1n);
  let x = modP(u * modPowP(v, ED_P - 2n));
  let root = modPowP(x, (ED_P + 3n) / 8n);
  if (modP(root * root) !== x) {
    root = modP(root * ED_I);
    if (modP(root * root) !== x) return null;
  }
  if (root === 0n && sign === 1) return null;
  if (Number(root & 1n) !== sign) root = ED_P - root;
  return [root, y, 1n, modP(root * y)];
}

const ED_BY = modP(4n * modPowP(5n, ED_P - 2n));
const ED_BX = (() => {
  const y2 = modP(ED_BY * ED_BY);
  const x2 = modP((y2 - 1n) * modPowP(modP(ED_D * y2 + 1n), ED_P - 2n));
  let x = modPowP(x2, (ED_P + 3n) / 8n);
  if (modP(x * x) !== x2) x = modP(x * ED_I);
  if (x & 1n) x = ED_P - x;
  return x;
})();
const ED_BASE = [ED_BX, ED_BY, 1n, modP(ED_BX * ED_BY)];

export function ed25519Verify(pubkey, message, signature) {
  if (pubkey.length !== 32 || signature.length !== 64) return false;
  const RBytes = signature.subarray(0, 32);
  const SBytes = signature.subarray(32, 64);
  const S = edDecodeLittle(SBytes);
  if (S >= ED_L) return false;
  const A = edDecodePoint(pubkey);
  const R = edDecodePoint(RBytes);
  if (!A || !R) return false;

  const hInput = new Uint8Array(64 + message.length);
  hInput.set(RBytes, 0);
  hInput.set(pubkey, 32);
  hInput.set(message, 64);
  const k = edDecodeLittle(sha512(hInput)) % ED_L;

  // Cofactor-checked verification `[8][S]B == [8]R + [8][k]A` (RFC 8032 §5.1.7)
  const lhs = edScalarMult(edScalarMult(ED_BASE, S), 8n);
  const rhs = edScalarMult(edPointAdd(R, edScalarMult(A, k)), 8n);
  return modP(lhs[0] * rhs[2]) === modP(rhs[0] * lhs[2]) &&
         modP(lhs[1] * rhs[2]) === modP(rhs[1] * lhs[2]);
}

export function hexFromBytes(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i++) s += bytes[i].toString(16).padStart(2, "0");
  return s;
}

export function bytesFromHex(hex) {
  const clean = hex.trim();
  if (clean.length !== 64 || !/^[0-9a-fA-F]{64}$/.test(clean)) return null;
  const out = new Uint8Array(32);
  for (let i = 0; i < 32; i++) out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  return out;
}

function bytesEqual(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

function concatBytes(...arrays) {
  let total = 0;
  for (const a of arrays) total += a.length;
  const out = new Uint8Array(total);
  let pos = 0;
  for (const a of arrays) {
    out.set(a, pos);
    pos += a.length;
  }
  return out;
}

// ============================================================================
// 2. Path Sanitization & Generational `(generation << 32) | slot` HostCapTable
// ============================================================================

export function sanitizeRelPath(path, allowEmpty = false) {
  if (path.length === 0) return allowEmpty ? { ok: true, value: "" } : { ok: false, err: ERR_INVALID };
  if (path.length > 240) return { ok: false, err: ERR_TOO_LARGE };
  const bytes = UTF8_ENC.encode(path);
  if (bytes[0] === 0x2f || bytes[bytes.length - 1] === 0x2f) {
    return { ok: false, err: ERR_PATH_TRAVERSAL };
  }
  for (let i = 0; i < bytes.length; i++) {
    const b = bytes[i];
    if (b < 0x20 || b === 0x7f || b === 0x5c || b === 0x3a) {
      return { ok: false, err: ERR_PATH_TRAVERSAL };
    }
  }
  const segs = path.split("/");
  for (const seg of segs) {
    if (seg.length === 0 || seg === "." || seg === "..") {
      return { ok: false, err: ERR_PATH_TRAVERSAL };
    }
  }
  return { ok: true, value: path };
}

export class HostCapTable {
  constructor(maxHandles = 64) {
    const cap = Math.max(1, Math.min(4096, maxHandles | 0));
    this.slots = Array.from({ length: cap }, () => ({
      occupied: false,
      revoked: false,
      generation: 1,
      owner: 0,
      kind: "AppCaps",
      resourceIdx: 0,
      quotaLeft: 0n,
    }));
  }

  static packHandle(slot, generation) {
    return (BigInt(generation >>> 0) << 32n) | BigInt(slot >>> 0);
  }

  static unpackHandle(rawBigInt) {
    const u = BigInt.asUintN(64, rawBigInt);
    return {
      slot: Number(u & 0xffffffffn),
      gen: Number(u >> 32n),
    };
  }

  mint(owner, kind, resourceIdx, quota = 0xffffffffffffffffn) {
    for (let i = 0; i < this.slots.length; i++) {
      const s = this.slots[i];
      if (!s.occupied) {
        s.occupied = true;
        s.revoked = false;
        s.owner = owner;
        s.kind = kind;
        s.resourceIdx = resourceIdx;
        s.quotaLeft = BigInt(quota);
        return HostCapTable.packHandle(i, s.generation);
      }
    }
    throw new MindVmError("VmTrap", "HandleLimitExceeded", "vm trap: host capability table slot quota exceeded (MC-5.1)");
  }

  _checkSlot(rawHandle, caller) {
    const { slot, gen } = HostCapTable.unpackHandle(rawHandle);
    if (gen === 0) {
      throw new MindVmError("VmTrap", "ForgedHandle", "vm trap: forged or unallocated capability handle (MC-3.1)");
    }
    if (slot < 0 || slot >= this.slots.length) {
      throw new MindVmError("VmTrap", "ForgedHandle", "vm trap: forged or unallocated capability handle (MC-3.1)");
    }
    const entry = this.slots[slot];
    if (!entry.occupied) {
      if (gen < entry.generation) {
        throw new MindVmError("VmTrap", "StaleGeneration", "vm trap: stale capability handle generation after close (MC-3.4)");
      }
      throw new MindVmError("VmTrap", "ForgedHandle", "vm trap: forged or unallocated capability handle (MC-3.1)");
    }
    if (entry.generation !== gen) {
      throw new MindVmError("VmTrap", "StaleGeneration", "vm trap: stale capability handle generation after close (MC-3.4)");
    }
    if (entry.owner !== caller) {
      throw new MindVmError("VmTrap", "WrongOwner", "vm trap: capability handle belongs to another actor (MC-3.1)");
    }
    if (entry.revoked) {
      throw new MindVmError("VmTrap", "RevokedCapability", "vm trap: capability handle has been revoked (MC-3.5)");
    }
    return entry;
  }

  validate(rawHandle, caller, expectedKind, cost = 0n) {
    const entry = this._checkSlot(rawHandle, caller);
    if (entry.kind !== expectedKind) {
      throw new MindVmError(
        "VmTrap",
        "KindMismatch",
        `vm trap: capability handle kind mismatch: expected ${expectedKind}, found ${entry.kind} (MC-3.7)`
      );
    }
    const c = BigInt(cost);
    if (c > 0n) {
      if (entry.quotaLeft < c) {
        throw new MindVmError("VmTrap", "RevokedCapability", "vm trap: capability handle has been revoked (MC-3.5)");
      }
      entry.quotaLeft -= c;
    }
    return entry.resourceIdx;
  }

  validateFs(rawHandle, caller, cost = 0n) {
    const entry = this._checkSlot(rawHandle, caller);
    let writable = false;
    if (entry.kind === "FsReadScope") writable = false;
    else if (entry.kind === "FsWriteScope") writable = true;
    else {
      throw new MindVmError(
        "VmTrap",
        "KindMismatch",
        `vm trap: capability handle kind mismatch: expected FsReadScope, found ${entry.kind} (MC-3.7)`
      );
    }
    const c = BigInt(cost);
    if (c > 0n) {
      if (entry.quotaLeft < c) {
        throw new MindVmError("VmTrap", "RevokedCapability", "vm trap: capability handle has been revoked (MC-3.5)");
      }
      entry.quotaLeft -= c;
    }
    return { mountIdx: entry.resourceIdx, writable };
  }

  close(rawHandle, caller) {
    const entry = this._checkSlot(rawHandle, caller);
    const kind = entry.kind;
    entry.occupied = false;
    entry.revoked = false;
    entry.generation = Math.max(2, (entry.generation + 1) >>> 0);
    return kind;
  }

  revoke(rawHandle) {
    const { slot, gen } = HostCapTable.unpackHandle(rawHandle);
    if (slot < 0 || slot >= this.slots.length) return false;
    const entry = this.slots[slot];
    if (entry.occupied && entry.generation === gen) {
      entry.revoked = true;
      return true;
    }
    return false;
  }
}

// ============================================================================
// 3. `.mapp` v1 Container Parser & Cryptographic Verifier (`MC-12.4`, `MV-N03/N04`)
// ============================================================================

const MAPP_MAGIC = new Uint8Array([0x4d, 0x49, 0x4e, 0x44, 0x2d, 0x41, 0x50, 0x50, 0x00]); // "MIND-APP\0"
const CID_DOMAIN = UTF8_ENC.encode("MIND-APP-CID-v1\0");
const SIG_DOMAIN = UTF8_ENC.encode("MIND-APP-SIG-v1\0");

class BinReader {
  constructor(bytes) {
    this.bytes = bytes;
    this.dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.pos = 0;
  }
  take(n) {
    if (this.pos + n > this.bytes.length) {
      throw new MindVmError("MappError", "Truncated", "mapp refused: truncated container section");
    }
    const s = this.bytes.subarray(this.pos, this.pos + n);
    this.pos += n;
    return s;
  }
  u8() { return this.take(1)[0]; }
  u16() { const p = this.pos; this.take(2); return this.dv.getUint16(p, true); }
  u32() { const p = this.pos; this.take(4); return this.dv.getUint32(p, true); }
  u64() { const p = this.pos; this.take(8); return this.dv.getBigUint64(p, true); }
  bytesField(maxLen) {
    const len = this.u32();
    if (len > maxLen) {
      throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (field exceeds maximum length)");
    }
    return new Uint8Array(this.take(len));
  }
  str(maxLen) {
    const b = this.bytesField(maxLen);
    try {
      return UTF8_DEC.decode(b);
    } catch {
      throw new MindVmError("MappError", "InvalidUtf8", "mapp refused: invalid UTF-8 string field");
    }
  }
  finish() {
    if (this.pos !== this.bytes.length) {
      throw new MindVmError("MappError", "TrailingBytes", "mapp refused: trailing bytes after final section");
    }
  }
}

export function parseAndVerifyMapp(rawBytes, expectedPubkey = null) {
  const bytes = rawBytes instanceof Uint8Array ? rawBytes : new Uint8Array(rawBytes);
  if (bytes.length < 17) {
    if (bytes.length >= 9 && !bytesEqual(bytes.subarray(0, 9), MAPP_MAGIC)) {
      throw new MindVmError("MappError", "BadMagic", "mapp refused: invalid magic header (expected `MIND-APP\\0`)");
    }
    throw new MindVmError("MappError", "Truncated", "mapp refused: truncated container section");
  }
  if (!bytesEqual(bytes.subarray(0, 9), MAPP_MAGIC)) {
    throw new MindVmError("MappError", "BadMagic", "mapp refused: invalid magic header (expected `MIND-APP\\0`)");
  }
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const major = dv.getUint16(9, true);
  const minor = dv.getUint16(11, true);
  if (major !== 1 || minor !== 0) {
    throw new MindVmError(
      "MappError",
      "UnsupportedVersion",
      `mapp refused: .mapp version ${major}.${minor} is unsupported; expected 1.0 (MC-12.4)`
    );
  }
  const secCount = dv.getUint32(13, true);
  if (secCount !== 4) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (section_count must be 4)");
  }

  let pos = 17;
  const takeSection = (expectedTag) => {
    if (pos + 5 > bytes.length) {
      throw new MindVmError("MappError", "Truncated", "mapp refused: truncated container section");
    }
    const tag = bytes[pos];
    if (tag !== expectedTag) {
      throw new MindVmError(
        "MappError",
        "InvalidSectionOrder",
        `mapp refused: expected section 0x${expectedTag.toString(16).padStart(2, "0")}, found 0x${tag.toString(16).padStart(2, "0")}`
      );
    }
    const len = dv.getUint32(pos + 1, true);
    pos += 5;
    if (pos + len > bytes.length) {
      throw new MindVmError("MappError", "Truncated", "mapp refused: truncated container section");
    }
    const slice = bytes.subarray(pos, pos + len);
    pos += len;
    return slice;
  };

  const s1 = takeSection(0x01);
  const s2 = takeSection(0x02);
  const s3 = takeSection(0x03);
  const cidCoverEnd = pos;
  const s4 = takeSection(0x04);
  if (pos !== bytes.length) {
    throw new MindVmError("MappError", "TrailingBytes", "mapp refused: trailing bytes after final section");
  }

  const expectedCid = sha256(concatBytes(CID_DOMAIN, bytes.subarray(0, cidCoverEnd)));

  // Decode Section 0x04 Provenance
  const r4 = new BinReader(s4);
  const artifactCid = new Uint8Array(r4.take(32));
  const buildKey = r4.str(256);
  const sigTag = r4.u8();
  let signature = null;
  if (sigTag === 1) {
    const pubkey = new Uint8Array(r4.take(32));
    const sig = new Uint8Array(r4.take(64));
    signature = { pubkey, signature: sig };
  } else if (sigTag !== 0) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (invalid provenance signature tag)");
  }
  r4.finish();

  if (!bytesEqual(artifactCid, expectedCid)) {
    throw new MindVmError("MappError", "ArtifactCidMismatch", "mapp refused: ArtifactCID SHA-256 digest mismatch (tampered container)");
  }

  const expPk = typeof expectedPubkey === "string" ? bytesFromHex(expectedPubkey) : expectedPubkey;
  if (!signature && expPk) {
    throw new MindVmError("MappError", "SignatureRequired", "mapp refused: package is unsigned, expected Ed25519 publisher signature");
  }
  if (signature) {
    if (expPk && !bytesEqual(signature.pubkey, expPk)) {
      throw new MindVmError("MappError", "PubkeyMismatch", "mapp refused: publisher Ed25519 public key does not match expected key");
    }
    const bkBytes = UTF8_ENC.encode(buildKey);
    const bkLen = new Uint8Array(4);
    new DataView(bkLen.buffer).setUint32(0, bkBytes.length, true);
    const sigMsg = concatBytes(SIG_DOMAIN, artifactCid, bkLen, bkBytes);
    if (!ed25519Verify(signature.pubkey, sigMsg, signature.signature)) {
      throw new MindVmError("MappError", "InvalidSignature", "mapp refused: invalid Ed25519 publisher signature (MC-9.2)");
    }
  }

  // Decode Section 0x01 Manifest
  const r1 = new BinReader(s1);
  const appId = r1.str(32);
  const title = r1.str(128);
  const version = r1.str(32);
  const entryComponent = r1.str(64);
  const entryExport = r1.str(64);
  const moduleCodeId = r1.str(96);
  const hasState = r1.u8();
  let stateSchema = null;
  if (hasState === 1) {
    const scVer = r1.u16();
    const scId = r1.str(96);
    if (scVer === 0 || (!scId.startsWith("mapp1:") && !scId.startsWith("mrn1:"))) {
      throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (invalid state_schema)");
    }
    stateSchema = { version: scVer, schemaId: scId };
  } else if (hasState !== 0) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (invalid state_schema tag)");
  }
  const maxMemoryPages = r1.u32();
  const fuelLimit = r1.u64();
  const needCount = r1.u32();
  if (needCount > 8) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (required_needs exceeds 8)");
  }
  const requiredNeeds = [];
  for (let i = 0; i < needCount; i++) {
    const binding = r1.str(32);
    const iface = r1.str(32);
    const maj = r1.u8();
    const resource = r1.str(32);
    const modeTag = r1.u8();
    if (modeTag !== 0 && modeTag !== 1) {
      throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (invalid Need mode)");
    }
    if (requiredNeeds.some((n) => n.binding === binding)) {
      throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (duplicate Need binding)");
    }
    requiredNeeds.push({
      binding,
      interface: iface,
      major: maj,
      resource,
      mode: modeTag === 0 ? "Refuse" : "Degrade",
    });
  }
  r1.finish();

  if (!appId || !/^[A-Za-z0-9._-]{1,32}$/.test(appId)) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (invalid app_id)");
  }
  if (!title || !version || !entryComponent || !entryExport || maxMemoryPages === 0 || maxMemoryPages > 1024 || fuelLimit === 0n) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest");
  }
  if (!moduleCodeId.startsWith("mapp1:") && !moduleCodeId.startsWith("mrn1:")) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (bad module_code_id)");
  }

  // Decode Section 0x02 Components
  const r2 = new BinReader(s2);
  const compCount = r2.u32();
  if (compCount === 0 || compCount > 16) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (component count must be 1..=16)");
  }
  const components = [];
  for (let i = 0; i < compCount; i++) {
    const name = r2.str(64);
    if (!name || components.some((c) => c.name === name)) {
      throw new MindVmError("MappError", "DuplicateComponent", `mapp refused: duplicate component \`${name}\``);
    }
    const wasmBytes = r2.bytesField(16 * 1024 * 1024);
    components.push({ name, wasmBytes });
  }
  r2.finish();
  if (!components.some((c) => c.name === entryComponent)) {
    throw new MindVmError("MappError", "MissingEntryComponent", `mapp refused: entry_component \`${entryComponent}\` missing from Section 0x02`);
  }

  // Decode Section 0x03 Assets
  const r3 = new BinReader(s3);
  const assetCount = r3.u32();
  if (assetCount > 256) {
    throw new MindVmError("MappError", "InvalidManifest", "mapp refused: invalid manifest (asset count exceeds 256)");
  }
  const assets = [];
  for (let i = 0; i < assetCount; i++) {
    const path = r3.str(128);
    const clean = sanitizeRelPath(path, false);
    if (!clean.ok) {
      throw new MindVmError("MappError", "InvalidAssetPath", `mapp refused: invalid asset path \`${path}\``);
    }
    if (assets.length > 0 && assets[assets.length - 1].path >= path) {
      throw new MindVmError("MappError", "UnsortedOrDuplicateAsset", `mapp refused: unsorted or duplicate asset \`${path}\``);
    }
    const expectedSha = new Uint8Array(r3.take(32));
    const data = r3.bytesField(16 * 1024 * 1024);
    if (!bytesEqual(sha256(data), expectedSha)) {
      throw new MindVmError("MappError", "AssetSha256Mismatch", `mapp refused: SHA-256 mismatch on packaged asset \`${path}\``);
    }
    assets.push({ path, sha256: expectedSha, data });
  }
  r3.finish();

  return {
    manifest: {
      appId,
      title,
      version,
      entryComponent,
      entryExport,
      moduleCodeId,
      stateSchema,
      maxMemoryPages,
      fuelLimit,
      requiredNeeds,
    },
    components,
    assets,
    provenance: { artifactCid, buildKey, signature },
  };
}

// ============================================================================
// 4. Wasm 1.0 Validator + Deterministic Bytecode Instrumenter -> WebAssembly.instantiate
// ============================================================================

const IMPORT_ALLOWLIST = new Map([
  ["mind:app@1.0::cap_close", { params: [0x7e], results: [0x7f] }],
  ["mind:console@1.0::log", { params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:console@1.0::arg_count", { params: [0x7e], results: [0x7f] }],
  ["mind:console@1.0::arg_read", { params: [0x7e, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:fs@1.0::scope_open", { params: [0x7e, 0x7f, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:fs@1.0::asset_read", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:fs@1.0::read_file", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:fs@1.0::write_file", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:fs@1.0::list_dir", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:store@1.0::open", { params: [0x7e], results: [0x7e] }],
  ["mind:store@1.0::load_state", { params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:store@1.0::save_state", { params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:store@1.0::epoch", { params: [0x7e], results: [0x7e] }],
  ["mind:ui@1.0::open_window", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:ui@1.0::clear", { params: [0x7e, 0x7f], results: [0x7f] }],
  ["mind:ui@1.0::fill_rect", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:ui@1.0::draw_text", { params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:ui@1.0::present", { params: [0x7e], results: [0x7f] }],
  ["mind:ui@1.0::poll_event", { params: [0x7e], results: [0x7e] }],
  ["mind:net@1.0::connect", { params: [0x7e, 0x7f, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:net@1.0::send", { params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:net@1.0::recv", { params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
  ["mind:clock@1.0::monotonic_ns", { params: [0x7e], results: [0x7e] }],
  ["mind:clock@1.0::wall_utc_s", { params: [0x7e], results: [0x7e] }],
  ["mind:host@1.0::charge_fuel", { params: [0x7e], results: [] }],
  ["mind:host@1.0::trap_code", { params: [0x7f, 0x7f, 0x7f], results: [] }],
  ["mind:host@1.0::iso_new", { params: [0x7e, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:host@1.0::iso_read", { params: [0x7e, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:host@1.0::iso_into", { params: [0x7e, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:host@1.0::iso_drop", { params: [0x7e], results: [] }],
  ["mind:host@1.0::cap_invoke", { params: [0x7e, 0x7e, 0x7e], results: [0x7e] }],
  ["mind:host@1.0::perform_effect", { params: [0x7f, 0x7f, 0x7f, 0x7f, 0x7e, 0x7f, 0x7f], results: [0x7e] }],
  ["mind:host@1.0::push_handler", { params: [0x7f], results: [] }],
  ["mind:host@1.0::pop_handler", { params: [], results: [] }],
]);

function readLebU32(bytes, state) {
  let result = 0, shift = 0;
  for (let i = 0; i < 5; i++) {
    if (state.pos >= bytes.length) throw new MindVmError("VmError", "Truncated", "wasm refused: truncated binary section");
    const b = bytes[state.pos++];
    result |= (b & 0x7f) << shift;
    if ((b & 0x80) === 0) return result >>> 0;
    shift += 7;
  }
  throw new MindVmError("VmError", "MalformedLeb128", "wasm refused: malformed LEB128 integer");
}

function skipLebSigned(bytes, state, maxBytes) {
  const start = state.pos;
  for (let i = 0; i < maxBytes; i++) {
    if (state.pos >= bytes.length) throw new MindVmError("VmError", "Truncated", "wasm refused: truncated binary section");
    const b = bytes[state.pos++];
    if ((b & 0x80) === 0) return bytes.subarray(start, state.pos);
  }
  throw new MindVmError("VmError", "MalformedLeb128", "wasm refused: malformed LEB128 integer");
}

function pushLebU32(out, val) {
  let v = val >>> 0;
  do {
    let b = v & 0x7f;
    v >>>= 7;
    if (v !== 0) b |= 0x80;
    out.push(b);
  } while (v !== 0);
}

function pushLebI32(out, val) {
  let v = val | 0;
  let more = true;
  while (more) {
    let b = v & 0x7f;
    v >>= 7;
    if ((v === 0 && (b & 0x40) === 0) || (v === -1 && (b & 0x40) !== 0)) more = false;
    else b |= 0x80;
    out.push(b);
  }
}

function pushLebI64(out, valBigInt) {
  let v = BigInt.asIntN(64, valBigInt);
  let more = true;
  while (more) {
    let b = Number(v & 0x7fn);
    v >>= 7n;
    if ((v === 0n && (b & 0x40) === 0) || (v === -1n && (b & 0x40) !== 0)) more = false;
    else b |= 0x80;
    out.push(b);
  }
}

function readWasmName(bytes, state) {
  const len = readLebU32(bytes, state);
  if (state.pos + len > bytes.length) throw new MindVmError("VmError", "Truncated", "wasm refused: truncated binary section");
  const slice = bytes.subarray(state.pos, state.pos + len);
  state.pos += len;
  try {
    return UTF8_DEC.decode(slice);
  } catch {
    throw new MindVmError("VmError", "InvalidUtf8", "wasm refused: invalid UTF-8 identifier");
  }
}

function writeWasmName(out, name) {
  const b = UTF8_ENC.encode(name);
  pushLebU32(out, b.length);
  for (let i = 0; i < b.length; i++) out.push(b[i]);
}

function writeWasmSection(out, id, payload) {
  out.push(id);
  pushLebU32(out, payload.length);
  for (let i = 0; i < payload.length; i++) out.push(payload[i]);
}

export function validateAndInstrumentWasm(wasmBytes, effectiveMaxPages, initialFuel = 5000000n, maxCallDepth = 128) {
  if (
    wasmBytes.length < 8 ||
    wasmBytes[0] !== 0x00 || wasmBytes[1] !== 0x61 || wasmBytes[2] !== 0x73 || wasmBytes[3] !== 0x6d ||
    wasmBytes[4] !== 0x01 || wasmBytes[5] !== 0x00 || wasmBytes[6] !== 0x00 || wasmBytes[7] !== 0x00
  ) {
    throw new MindVmError("VmError", "BadMagicOrVersion", "wasm refused: expected `\\0asm` version 1 header");
  }

  const st = { pos: 8 };
  let lastSecId = 0;
  const rawSections = new Map();
  let compMeta = null;

  const types = [];
  const imports = [];
  const funcTypeIndices = [];
  let memory = null;
  const globals = []; // raw global entries
  const exportsList = [];
  const codeBodies = [];

  while (st.pos < wasmBytes.length) {
    const secId = wasmBytes[st.pos++];
    const secLen = readLebU32(wasmBytes, st);
    if (st.pos + secLen > wasmBytes.length) {
      throw new MindVmError("VmError", "Truncated", "wasm refused: truncated binary section");
    }
    const secBytes = wasmBytes.subarray(st.pos, st.pos + secLen);
    st.pos += secLen;

    if (secId === 0) {
      const cst = { pos: 0 };
      const cname = readWasmName(secBytes, cst);
      if (cname === "mind.component") {
        const p = secBytes.subarray(cst.pos);
        const COMP_MAGIC = UTF8_ENC.encode("mind.wasm.component\0");
        if (p.length < 28 || !bytesEqual(p.subarray(0, 20), COMP_MAGIC)) {
          throw new MindVmError("VmError", "MissingComponentMetadata", "wasm refused: invalid `mind.component` custom section");
        }
        const pdv = new DataView(p.buffer, p.byteOffset, p.byteLength);
        const abiMajor = pdv.getUint16(20, true);
        const abiMinor = pdv.getUint16(22, true);
        const idlMajor = pdv.getUint16(24, true);
        const idlMinor = pdv.getUint16(26, true);
        if (abiMajor !== 1 || (abiMinor !== 0 && abiMinor !== 1)) {
          throw new MindVmError(
            "VmError",
            "UnsupportedComponentAbiVersion",
            `wasm refused: \`mind.wasm.component\` version ${abiMajor}.${abiMinor} is unsupported; expected 1.0 or 1.1 (MC-12.4)`
          );
        }
        if (idlMajor !== 0 || idlMinor !== 2) {
          throw new MindVmError(
            "VmError",
            "UnsupportedIdlVersion",
            `wasm refused: MIND IDL version ${idlMajor}.${idlMinor} is unsupported; expected 0.2 (MC-12.4)`
          );
        }
        compMeta = { abiMajor, abiMinor, profile: abiMinor === 0 ? "core-det-1.0" : "app-fp-1.1" };
      }
      continue;
    }

    if (secId > 12 || (secId !== 12 && secId <= lastSecId)) {
      throw new MindVmError("VmError", "InvalidSectionOrderOrId", `wasm refused: invalid section id ${secId}`);
    }
    lastSecId = secId;
    rawSections.set(secId, secBytes);

    const sst = { pos: 0 };
    if (secId === 1) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) {
        if (secBytes[sst.pos++] !== 0x60) throw new MindVmError("VmError", "UnknownOpcode", "wasm refused: expected 0x60 func type");
        const pc = readLebU32(secBytes, sst);
        const params = [];
        for (let k = 0; k < pc; k++) params.push(secBytes[sst.pos++]);
        const rc = readLebU32(secBytes, sst);
        if (rc > 1) throw new MindVmError("VmError", "MultiValueUnsupported", "wasm refused: multi-value results unsupported in v1");
        const results = [];
        for (let k = 0; k < rc; k++) results.push(secBytes[sst.pos++]);
        types.push({ params, results });
      }
    } else if (secId === 2) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) {
        const mod = readWasmName(secBytes, sst);
        const name = readWasmName(secBytes, sst);
        const kind = secBytes[sst.pos++];
        if (mod === "wasi_snapshot_preview1" || mod.startsWith("wasi:") || mod.startsWith("wasi_")) {
          throw new MindVmError(
            "VmError",
            "ProhibitedWasiImport",
            `wasm refused: implicit WASI import \`${mod}::${name}\` is prohibited (MC-3.1, RFC 002 §3.1)`
          );
        }
        if (kind !== 0x00) {
          throw new MindVmError("VmError", "UnknownImport", `wasm refused: unknown or unauthorized host import \`${mod}::${name}\` (MC-3.1)`);
        }
        const tidx = readLebU32(secBytes, sst);
        imports.push({ mod, name, tidx });
      }
    } else if (secId === 3) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) funcTypeIndices.push(readLebU32(secBytes, sst));
    } else if (secId === 5) {
      const cnt = readLebU32(secBytes, sst);
      if (cnt > 1) throw new MindVmError("VmError", "MultipleMemoriesUnsupported", "wasm refused: at most 1 linear memory allowed");
      if (cnt === 1) {
        const flags = readLebU32(secBytes, sst);
        const minPages = readLebU32(secBytes, sst);
        const maxPages = (flags & 1) ? readLebU32(secBytes, sst) : null;
        if (minPages > effectiveMaxPages) {
          throw new MindVmError(
            "VmError",
            "MemoryLimitExceedsCeiling",
            `wasm refused: initial memory ${minPages} pages exceeds ceiling ${effectiveMaxPages} pages (MC-5.1)`
          );
        }
        memory = { minPages, maxPages };
      }
    } else if (secId === 6) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) {
        const itemStart = sst.pos;
        const vt = secBytes[sst.pos++];
        const mut = secBytes[sst.pos++];
        while (sst.pos < secBytes.length && secBytes[sst.pos] !== 0x0b) {
          const op = secBytes[sst.pos++];
          if (op === 0x41) skipLebSigned(secBytes, sst, 5);
          else if (op === 0x42) skipLebSigned(secBytes, sst, 10);
          else if (op === 0x43) sst.pos += 4;
          else if (op === 0x44) sst.pos += 8;
          else if (op === 0x23) readLebU32(secBytes, sst);
        }
        sst.pos++; // 0x0b
        globals.push({ vt, mut, raw: secBytes.subarray(itemStart, sst.pos) });
      }
    } else if (secId === 7) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) {
        const name = readWasmName(secBytes, sst);
        const kind = secBytes[sst.pos++];
        const index = readLebU32(secBytes, sst);
        exportsList.push({ name, kind, index });
      }
    } else if (secId === 10) {
      const cnt = readLebU32(secBytes, sst);
      for (let i = 0; i < cnt; i++) {
        const blen = readLebU32(secBytes, sst);
        codeBodies.push(secBytes.subarray(sst.pos, sst.pos + blen));
        sst.pos += blen;
      }
    }
  }

  if (!compMeta) {
    throw new MindVmError("VmError", "MissingComponentMetadata", "wasm refused: missing required `mind.component` custom section");
  }

  const allowFloat = compMeta.profile === "app-fp-1.1";
  const isFloatByte = (b) => b === 0x7d || b === 0x7c;
  if (!allowFloat) {
    for (const ft of types) {
      if (ft.params.some(isFloatByte) || ft.results.some(isFloatByte)) {
        throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
      }
    }
    for (const g of globals) {
      if (isFloatByte(g.vt)) {
        throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
      }
    }
  }

  // Verify every import against allowlist (`MC-3.1`)
  for (const imp of imports) {
    const key = `${imp.mod}::${imp.name}`;
    const spec = IMPORT_ALLOWLIST.get(key);
    if (!spec) {
      throw new MindVmError("VmError", "UnknownImport", `wasm refused: unknown or unauthorized host import \`${key}\` (MC-3.1)`);
    }
    const ft = types[imp.tidx];
    if (
      !ft ||
      ft.params.length !== spec.params.length ||
      ft.results.length !== spec.results.length ||
      !ft.params.every((v, i) => v === spec.params[i]) ||
      !ft.results.every((v, i) => v === spec.results[i])
    ) {
      throw new MindVmError("VmError", "ImportSignatureMismatch", `wasm refused: signature mismatch on host import \`${key}\``);
    }
  }

  if (funcTypeIndices.length !== codeBodies.length) {
    throw new MindVmError("VmError", "CodeCountMismatch", "wasm refused: function count != code count");
  }

  // Intern helper function types at end of `types` (preserving existing type indices!)
  const internType = (params, results) => {
    const found = types.findIndex(
      (t) =>
        t.params.length === params.length &&
        t.results.length === results.length &&
        t.params.every((v, i) => v === params[i]) &&
        t.results.every((v, i) => v === results[i])
    );
    if (found >= 0) return found;
    types.push({ params, results });
    return types.length - 1;
  };

  const tVoid = internType([], []);
  const tMemGrow = memory ? internType([0x7f], [0x7f]) : -1;
  const tCanonF32 = allowFloat ? internType([0x7d], [0x7d]) : -1;
  const tCanonF64 = allowFloat ? internType([0x7c], [0x7c]) : -1;

  // Appended instrumentation globals (preserving existing global indices!)
  const gFuel = globals.length;
  const gDepth = globals.length + 1;
  const gTrap = globals.length + 2;
  const gSteps = globals.length + 3;

  // Appended instrumentation helper functions (preserving existing function indices!)
  let nextHelperFidx = imports.length + funcTypeIndices.length;
  const fnCharge = nextHelperFidx++;
  const helperDefs = []; // { tidx, bodyBytes }

  // Helper 1: `$fn_charge`: `$G_STEPS += 1; if ($G_FUEL == 0) { $G_TRAP = 1; unreachable; } $G_FUEL -= 1;`
  {
    const b = [0x00]; // 0 locals
    b.push(0x23); pushLebU32(b, gSteps);
    b.push(0x42, 0x01, 0x7c); // i64.const 1; i64.add
    b.push(0x24); pushLebU32(b, gSteps);

    b.push(0x23); pushLebU32(b, gFuel);
    b.push(0x50); // i64.eqz
    b.push(0x04, 0x40); // if
    b.push(0x41, 0x01); // i32.const 1 (OutOfFuel)
    b.push(0x24); pushLebU32(b, gTrap);
    b.push(0x00, 0x0b); // unreachable; end
    b.push(0x23); pushLebU32(b, gFuel);
    b.push(0x42, 0x01, 0x7d); // i64.const 1; i64.sub
    b.push(0x24); pushLebU32(b, gFuel);
    b.push(0x0b);
    helperDefs.push({ tidx: tVoid, body: new Uint8Array(b) });
  }

  let fnCanonF32 = -1;
  let fnCanonF64 = -1;
  if (allowFloat) {
    fnCanonF32 = nextHelperFidx++;
    const b32 = [
      0x00, // 0 locals
      0x20, 0x00, 0x20, 0x00, 0x5c, // local.get 0; local.get 0; f32.ne
      0x04, 0x7d, // if (result f32)
      0x43, 0x00, 0x00, 0xc0, 0x7f, // f32.const 0x7fc00000
      0x05, // else
      0x20, 0x00, // local.get 0
      0x0b, 0x0b, // end; end
    ];
    helperDefs.push({ tidx: tCanonF32, body: new Uint8Array(b32) });

    fnCanonF64 = nextHelperFidx++;
    const b64 = [
      0x00, // 0 locals
      0x20, 0x00, 0x20, 0x00, 0x62, // local.get 0; local.get 0; f64.ne
      0x04, 0x7c, // if (result f64)
      0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x7f, // f64.const 0x7ff8000000000000
      0x05, // else
      0x20, 0x00, // local.get 0
      0x0b, 0x0b, // end; end
    ];
    helperDefs.push({ tidx: tCanonF64, body: new Uint8Array(b64) });
  }

  let fnMemGrow = -1;
  if (memory) {
    fnMemGrow = nextHelperFidx++;
    const effMax = Math.min(memory.maxPages ?? effectiveMaxPages, effectiveMaxPages);
    // param 0 = delta (i32) -> result i32; local 1 = cost (i64)
    const bm = [0x01, 0x01, 0x7e]; // 1 local of i64
    // if delta < 0 || memory.size + delta >_u effMax -> $G_TRAP = 3 (OutOfMemory); unreachable
    bm.push(0x20, 0x00, 0x41, 0x00, 0x48); // delta <s 0
    bm.push(0x3f, 0x00, 0x20, 0x00, 0x6a); // memory.size + delta
    bm.push(0x41); pushLebI32(bm, effMax);
    bm.push(0x4b, 0x72); // i32.gt_u; i32.or
    bm.push(0x04, 0x40);
    bm.push(0x41, 0x03); // OutOfMemory = 3
    bm.push(0x24); pushLebU32(bm, gTrap);
    bm.push(0x00, 0x0b);

    // cost = (delta as u64) * 64
    bm.push(0x20, 0x00, 0xad, 0x42); pushLebI64(bm, 64n); bm.push(0x7e, 0x22, 0x01); // local.tee 1
    bm.push(0x23); pushLebU32(bm, gFuel);
    bm.push(0x56); // i64.gt_u (cost > fuel)
    bm.push(0x04, 0x40);
    bm.push(0x41, 0x01); // OutOfFuel = 1
    bm.push(0x24); pushLebU32(bm, gTrap);
    bm.push(0x00, 0x0b);

    bm.push(0x23); pushLebU32(bm, gFuel);
    bm.push(0x20, 0x01, 0x7d); // fuel - cost
    bm.push(0x24); pushLebU32(bm, gFuel);

    bm.push(0x20, 0x00, 0x40, 0x00); // local.get 0; memory.grow 0
    bm.push(0x0b);
    helperDefs.push({ tidx: tMemGrow, body: new Uint8Array(bm) });
  }

  // Instrument every original function body
  const instrumentedBodies = codeBodies.map((rawBody, idx) => {
    const ft = types[funcTypeIndices[idx]];
    return instrumentFunctionBody(
      rawBody,
      ft,
      allowFloat,
      maxCallDepth,
      gDepth,
      gTrap,
      fnCharge,
      fnCanonF32,
      fnCanonF64,
      fnMemGrow
    );
  });

  // Reassemble instrumented Wasm 1.0 binary
  const out = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

  // Section 1: Types
  {
    const s = [];
    pushLebU32(s, types.length);
    for (const ft of types) {
      s.push(0x60);
      pushLebU32(s, ft.params.length);
      for (const p of ft.params) s.push(p);
      pushLebU32(s, ft.results.length);
      for (const r of ft.results) s.push(r);
    }
    writeWasmSection(out, 1, s);
  }

  // Section 2: Imports (unchanged)
  if (rawSections.has(2)) writeWasmSection(out, 2, rawSections.get(2));

  // Section 3: Functions (original + appended helpers)
  {
    const s = [];
    pushLebU32(s, funcTypeIndices.length + helperDefs.length);
    for (const tidx of funcTypeIndices) pushLebU32(s, tidx);
    for (const h of helperDefs) pushLebU32(s, h.tidx);
    writeWasmSection(out, 3, s);
  }

  // Section 4: Table (unchanged)
  if (rawSections.has(4)) writeWasmSection(out, 4, rawSections.get(4));

  // Section 5: Memory (clamped to effectiveMaxPages)
  if (memory) {
    const effMax = Math.min(memory.maxPages ?? effectiveMaxPages, effectiveMaxPages);
    const s = [];
    pushLebU32(s, 1);
    s.push(0x01);
    pushLebU32(s, memory.minPages);
    pushLebU32(s, effMax);
    writeWasmSection(out, 5, s);
  }

  // Section 6: Globals (original + 4 instrumentation globals)
  {
    const s = [];
    pushLebU32(s, globals.length + 4);
    for (const g of globals) {
      for (let i = 0; i < g.raw.length; i++) s.push(g.raw[i]);
    }
    // gFuel: mut i64
    s.push(0x7e, 0x01, 0x42); pushLebI64(s, BigInt(initialFuel)); s.push(0x0b);
    // gDepth: mut i32
    s.push(0x7f, 0x01, 0x41, 0x00, 0x0b);
    // gTrap: mut i32
    s.push(0x7f, 0x01, 0x41, 0x00, 0x0b);
    // gSteps: mut i64
    s.push(0x7e, 0x01, 0x42, 0x00, 0x0b);
    writeWasmSection(out, 6, s);
  }

  // Section 7: Exports (original + instrumentation globals + memory if not already exported)
  {
    const hasMemExport = exportsList.some((e) => e.kind === 0x02 && e.name === "memory");
    const extraExports = [
      { name: "__mind_fuel", kind: 0x03, index: gFuel },
      { name: "__mind_depth", kind: 0x03, index: gDepth },
      { name: "__mind_trap", kind: 0x03, index: gTrap },
      { name: "__mind_steps", kind: 0x03, index: gSteps },
    ];
    if (memory && !hasMemExport) {
      extraExports.push({ name: "memory", kind: 0x02, index: 0 });
    }
    const allExp = [...exportsList, ...extraExports];
    const s = [];
    pushLebU32(s, allExp.length);
    for (const e of allExp) {
      writeWasmName(s, e.name);
      s.push(e.kind);
      pushLebU32(s, e.index);
    }
    writeWasmSection(out, 7, s);
  }

  // Section 8 (Start) & Section 9 (Elem) & Section 12 (DataCount)
  if (rawSections.has(8)) writeWasmSection(out, 8, rawSections.get(8));
  if (rawSections.has(9)) writeWasmSection(out, 9, rawSections.get(9));
  if (rawSections.has(12)) writeWasmSection(out, 12, rawSections.get(12));

  // Section 10: Code (instrumented original bodies + helper bodies)
  {
    const s = [];
    const allBodies = [...instrumentedBodies, ...helperDefs.map((h) => h.body)];
    pushLebU32(s, allBodies.length);
    for (const body of allBodies) {
      pushLebU32(s, body.length);
      for (let i = 0; i < body.length; i++) s.push(body[i]);
    }
    writeWasmSection(out, 10, s);
  }

  // Section 11: Data (unchanged)
  if (rawSections.has(11)) writeWasmSection(out, 11, rawSections.get(11));

  return {
    instrumentedWasm: new Uint8Array(out),
    profile: compMeta.profile,
    minPages: memory ? memory.minPages : 0,
    effectiveMaxPages: memory ? Math.min(memory.maxPages ?? effectiveMaxPages, effectiveMaxPages) : 0,
  };
}

const F32_PRODUCING_OPS = new Set([
  0x2a, 0x43, 0x8b, 0x8c, 0x8d, 0x8e, 0x8f, 0x90, 0x91,
  0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98,
  0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xbe,
]);
const F64_PRODUCING_OPS = new Set([
  0x2b, 0x44, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f,
  0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6,
  0xb7, 0xb8, 0xb9, 0xba, 0xbb, 0xbf,
]);
const ANY_FLOAT_OPS = new Set([
  ...F32_PRODUCING_OPS,
  ...F64_PRODUCING_OPS,
  0x38, 0x39,
  0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60,
  0x61, 0x62, 0x63, 0x64, 0x65, 0x66,
  0xa8, 0xa9, 0xaa, 0xab, 0xae, 0xaf, 0xb0, 0xb1, 0xbc, 0xbd,
]);

function instrumentFunctionBody(
  rawBody,
  ft,
  allowFloat,
  maxCallDepth,
  gDepth,
  gTrap,
  fnCharge,
  fnCanonF32,
  fnCanonF64,
  fnMemGrow
) {
  const st = { pos: 0 };
  const localVecCount = readLebU32(rawBody, st);
  for (let i = 0; i < localVecCount; i++) {
    readLebU32(rawBody, st);
    const lvt = rawBody[st.pos++];
    if (!allowFloat && (lvt === 0x7d || lvt === 0x7c)) {
      throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
    }
  }
  const localsHeader = rawBody.subarray(0, st.pos);
  const out = Array.from(localsHeader);

  // Prolog: `$G_DEPTH += 1; if ($G_DEPTH >= maxCallDepth) { $G_TRAP = 2; unreachable; }`
  out.push(0x23); pushLebU32(out, gDepth);
  out.push(0x41, 0x01, 0x6a);
  out.push(0x24); pushLebU32(out, gDepth);
  out.push(0x23); pushLebU32(out, gDepth);
  out.push(0x41); pushLebI32(out, maxCallDepth);
  out.push(0x4e); // i32.ge_s
  out.push(0x04, 0x40);
  out.push(0x41, 0x02); // StackOverflow = 2
  out.push(0x24); pushLebU32(out, gTrap);
  out.push(0x00, 0x0b);

  // Wrapper `block <retType>` so every `return` / root `br` exits through `$G_DEPTH -= 1`!
  const retBlockType = ft.results.length === 1 ? ft.results[0] : 0x40;
  out.push(0x02, retBlockType);

  let innerDepth = 0;
  while (st.pos < rawBody.length) {
    const opStart = st.pos;
    const op = rawBody[st.pos++];

    if (!allowFloat && ANY_FLOAT_OPS.has(op)) {
      throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
    }

    // Final `end` of the function itself
    if (op === 0x0b && innerDepth === 0 && st.pos === rawBody.length) {
      break;
    }

    if (op === 0x02 || op === 0x03 || op === 0x04) {
      const bt = rawBody[st.pos++];
      if (!allowFloat && (bt === 0x7d || bt === 0x7c)) {
        throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
      }
      if (op === 0x04) {
        out.push(0x10); pushLebU32(out, fnCharge);
      }
      out.push(op, bt);
      if (op === 0x03) {
        // Charge fuel at loop header too so tight empty `loop { br 0 }` always burns fuel!
        out.push(0x10); pushLebU32(out, fnCharge);
      }
      innerDepth++;
      continue;
    }
    if (op === 0x05) {
      out.push(0x05);
      continue;
    }
    if (op === 0x0b) {
      innerDepth--;
      if (innerDepth < 0) {
        throw new MindVmError("VmError", "UnbalancedControlFlow", "wasm validation failed: unbalanced control flow");
      }
      out.push(0x0b);
      continue;
    }

    // Charge 1 unit of fuel before executable instruction
    out.push(0x10); pushLebU32(out, fnCharge);

    if (op === 0x0f) {
      // Replace `return` with `br innerDepth` targeting wrapper `block <retType>`!
      out.push(0x0c); pushLebU32(out, innerDepth);
      continue;
    }

    if (op === 0x40) {
      const memIdx = rawBody[st.pos++];
      if (memIdx !== 0 || fnMemGrow < 0) {
        throw new MindVmError("VmError", "MultipleMemoriesUnsupported", "wasm refused: invalid memory.grow");
      }
      out.push(0x10); pushLebU32(out, fnMemGrow);
      continue;
    }

    // Copy original instruction + its immediate operands
    if (op === 0x0c || op === 0x0d || op === 0x10 || op === 0x20 || op === 0x21 || op === 0x22 || op === 0x23 || op === 0x24) {
      readLebU32(rawBody, st);
    } else if (op === 0x0e) {
      const n = readLebU32(rawBody, st);
      for (let i = 0; i <= n; i++) readLebU32(rawBody, st);
    } else if (op === 0x11) {
      readLebU32(rawBody, st);
      st.pos++; // table 0x00
    } else if (op >= 0x28 && op <= 0x3e) {
      readLebU32(rawBody, st); // align
      readLebU32(rawBody, st); // offset
    } else if (op === 0x3f) {
      st.pos++; // memory 0x00
    } else if (op === 0x41) {
      skipLebSigned(rawBody, st, 5);
    } else if (op === 0x42) {
      skipLebSigned(rawBody, st, 10);
    } else if (op === 0x43) {
      st.pos += 4;
    } else if (op === 0x44) {
      st.pos += 8;
    } else if (op === 0xfc) {
      const sub = readLebU32(rawBody, st);
      if (sub <= 7 && !allowFloat) {
        throw new MindVmError("VmError", "FloatDisallowedInCoreDet", "wasm refused: floating-point types/instructions prohibited in `core-det` 1.0 profile");
      }
      if (sub === 10) st.pos += 2;
      else if (sub === 11) st.pos += 1;
      else if (sub > 7) throw new MindVmError("VmError", "UnknownMiscOpcode", `wasm refused: unsupported 0xFC opcode ${sub}`);
    }

    for (let p = opStart; p < st.pos; p++) out.push(rawBody[p]);

    // Canonical quiet-NaN normalization (`0x7fc00000` / `0x7ff8000000000000`)
    if (allowFloat && F32_PRODUCING_OPS.has(op)) {
      out.push(0x10); pushLebU32(out, fnCanonF32);
    } else if (allowFloat && F64_PRODUCING_OPS.has(op)) {
      out.push(0x10); pushLebU32(out, fnCanonF64);
    }
  }

  // Close wrapper block, decrement `$G_DEPTH`, and close function!
  out.push(0x0b);
  out.push(0x23); pushLebU32(out, gDepth);
  out.push(0x41, 0x01, 0x6b); // i32.sub
  out.push(0x24); pushLebU32(out, gDepth);
  out.push(0x0b);

  return new Uint8Array(out);
}

// ============================================================================
// 5. Exact 2D `UiCanvas` (`glyph_8x8` + HTML5 `<canvas>` + Binary `P6` PPM + TUI)
// ============================================================================

const GLYPH_MAP = {
  " ": [0, 0, 0, 0, 0, 0, 0, 0],
  "!": [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
  "-": [0x00, 0x00, 0x00, 0x7e, 0x00, 0x00, 0x00, 0x00],
  ".": [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
  ":": [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
  "=": [0x00, 0x00, 0x7e, 0x00, 0x7e, 0x00, 0x00, 0x00],
  "/": [0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x00],
  "_": [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7e, 0x00],
  "0": [0x3c, 0x66, 0x6e, 0x76, 0x66, 0x66, 0x3c, 0x00],
  "1": [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7e, 0x00],
  "2": [0x3c, 0x66, 0x06, 0x1c, 0x30, 0x60, 0x7e, 0x00],
  "3": [0x3c, 0x66, 0x06, 0x1c, 0x06, 0x66, 0x3c, 0x00],
  "4": [0x0c, 0x1c, 0x3c, 0x6c, 0x7e, 0x0c, 0x0c, 0x00],
  "5": [0x7e, 0x60, 0x7c, 0x06, 0x06, 0x66, 0x3c, 0x00],
  "6": [0x1c, 0x30, 0x60, 0x7c, 0x66, 0x66, 0x3c, 0x00],
  "7": [0x7e, 0x06, 0x0c, 0x18, 0x30, 0x30, 0x30, 0x00],
  "8": [0x3c, 0x66, 0x66, 0x3c, 0x66, 0x66, 0x3c, 0x00],
  "9": [0x3c, 0x66, 0x66, 0x3e, 0x06, 0x0c, 0x38, 0x00],
  "A": [0x3c, 0x66, 0x66, 0x7e, 0x66, 0x66, 0x66, 0x00],
  "B": [0x7c, 0x66, 0x66, 0x7c, 0x66, 0x66, 0x7c, 0x00],
  "C": [0x3c, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3c, 0x00],
  "D": [0x78, 0x6c, 0x66, 0x66, 0x66, 0x6c, 0x78, 0x00],
  "E": [0x7e, 0x60, 0x60, 0x7c, 0x60, 0x60, 0x7e, 0x00],
  "F": [0x7e, 0x60, 0x60, 0x7c, 0x60, 0x60, 0x60, 0x00],
  "G": [0x3c, 0x66, 0x60, 0x6e, 0x66, 0x66, 0x3e, 0x00],
  "H": [0x66, 0x66, 0x66, 0x7e, 0x66, 0x66, 0x66, 0x00],
  "I": [0x3c, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3c, 0x00],
  "J": [0x1e, 0x0c, 0x0c, 0x0c, 0x6c, 0x6c, 0x38, 0x00],
  "K": [0x66, 0x6c, 0x78, 0x70, 0x78, 0x6c, 0x66, 0x00],
  "L": [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7e, 0x00],
  "M": [0x63, 0x77, 0x7f, 0x6b, 0x63, 0x63, 0x63, 0x00],
  "N": [0x66, 0x76, 0x7e, 0x7e, 0x6e, 0x66, 0x66, 0x00],
  "O": [0x3c, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x00],
  "P": [0x7c, 0x66, 0x66, 0x7c, 0x60, 0x60, 0x60, 0x00],
  "Q": [0x3c, 0x66, 0x66, 0x66, 0x6a, 0x6c, 0x36, 0x00],
  "R": [0x7c, 0x66, 0x66, 0x7c, 0x6c, 0x66, 0x66, 0x00],
  "S": [0x3c, 0x66, 0x60, 0x3c, 0x06, 0x66, 0x3c, 0x00],
  "T": [0x7e, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
  "U": [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x00],
  "V": [0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x18, 0x00],
  "W": [0x63, 0x63, 0x63, 0x6b, 0x7f, 0x77, 0x63, 0x00],
  "X": [0x66, 0x66, 0x3c, 0x18, 0x3c, 0x66, 0x66, 0x00],
  "Y": [0x66, 0x66, 0x66, 0x3c, 0x18, 0x18, 0x18, 0x00],
  "Z": [0x7e, 0x06, 0x0c, 0x18, 0x30, 0x60, 0x7e, 0x00],
};

function glyph8x8(ch) {
  const up = ch.length === 1 && ch >= "a" && ch <= "z" ? ch.toUpperCase() : ch;
  if (Object.prototype.hasOwnProperty.call(GLYPH_MAP, up)) return GLYPH_MAP[up];
  const b = ch.codePointAt(0) & 0x7f;
  return [0x7e, 0x42, 0x42 | ((b & 0x0f) << 1), 0x42, 0x42 | ((b >>> 3) << 1), 0x42, 0x7e, 0x00];
}

export class UiCanvas {
  constructor(title, width, height) {
    if (width <= 0 || height <= 0 || width > 1024 || height > 768) return null;
    this.title = title;
    this.width = width;
    this.height = height;
    this.pixels = new Uint32Array(width * height);
    this.presents = 0;
    this.textDraws = [];
    this.events = [];
  }

  clear(rgb) {
    this.pixels.fill((rgb >>> 0) & 0x00ffffff);
    this.textDraws = [];
  }

  fillRect(x, y, w, h, rgb) {
    if (w <= 0 || h <= 0) return;
    const color = (rgb >>> 0) & 0x00ffffff;
    const x0 = Math.max(0, x | 0);
    const y0 = Math.max(0, y | 0);
    const xEnd = Math.min(this.width, Math.max(0, (x | 0) + (w | 0)));
    const yEnd = Math.min(this.height, Math.max(0, (y | 0) + (h | 0)));
    for (let py = y0; py < yEnd; py++) {
      const row = py * this.width;
      for (let px = x0; px < xEnd; px++) {
        this.pixels[row + px] = color;
      }
    }
  }

  drawText(x, y, text, rgb) {
    const color = (rgb >>> 0) & 0x00ffffff;
    if (this.textDraws.length < 128) {
      this.textDraws.push({ x: x | 0, y: y | 0, text });
    }
    let cx = x | 0;
    const baseY = y | 0;
    for (const ch of text) {
      if (ch === "\n") break;
      const g = glyph8x8(ch);
      for (let r = 0; r < 8; r++) {
        const py = baseY + r;
        if (py < 0 || py >= this.height) continue;
        const rowBits = g[r];
        for (let c = 0; c < 8; c++) {
          if (((rowBits >>> (7 - c)) & 1) !== 0) {
            const px = cx + c;
            if (px >= 0 && px < this.width) {
              this.pixels[py * this.width + px] = color;
            }
          }
        }
      }
      cx += 8;
    }
  }

  present() {
    this.presents = (this.presents + 1) >>> 0;
  }

  pushEvent(kind, code) {
    if (this.events.length >= 256) return false;
    this.events.push((BigInt(kind >>> 0) << 32n) | BigInt(code >>> 0));
    return true;
  }

  pollEvent() {
    return this.events.length > 0 ? this.events.shift() : 0n;
  }

  toPpm() {
    const header = UTF8_ENC.encode(`P6\n${this.width} ${this.height}\n255\n`);
    const out = new Uint8Array(header.length + this.pixels.length * 3);
    out.set(header, 0);
    let pos = header.length;
    for (let i = 0; i < this.pixels.length; i++) {
      const px = this.pixels[i];
      out[pos++] = (px >>> 16) & 0xff;
      out[pos++] = (px >>> 8) & 0xff;
      out[pos++] = px & 0xff;
    }
    return out;
  }

  toTuiString() {
    const COLS = 74, ROWS = 16;
    const grid = Array.from({ length: ROWS }, () => new Uint8Array(COLS).fill(0x20));
    for (const d of this.textDraws) {
      const col = Math.floor((Math.max(0, d.x) * COLS) / Math.max(1, this.width));
      const row = Math.floor((Math.max(0, d.y) * ROWS) / Math.max(1, this.height));
      if (row < ROWS) {
        const tb = UTF8_ENC.encode(d.text);
        for (let i = 0; i < tb.length; i++) {
          if (col + i < COLS && tb[i] >= 0x20 && tb[i] <= 0x7e) {
            grid[row][col + i] = tb[i];
          }
        }
      }
    }
    let head = `+-- [ ${this.title} (${this.width}x${this.height}, frame ${this.presents}) ] `;
    while (head.length < COLS + 1) head += "-";
    let out = head + "+\n";
    for (const r of grid) {
      out += "|" + String.fromCharCode(...r) + "|\n";
    }
    out += "+" + "-".repeat(COLS) + "+\n";
    return out;
  }

  renderToHtmlCanvas(canvasEl) {
    if (!canvasEl) return;
    canvasEl.width = this.width;
    canvasEl.height = this.height;
    const ctx = canvasEl.getContext("2d");
    const img = ctx.createImageData(this.width, this.height);
    const dst = img.data;
    for (let i = 0; i < this.pixels.length; i++) {
      const px = this.pixels[i];
      dst[i * 4 + 0] = (px >>> 16) & 0xff;
      dst[i * 4 + 1] = (px >>> 8) & 0xff;
      dst[i * 4 + 2] = px & 0xff;
      dst[i * 4 + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);
  }
}

// ============================================================================
// 6. Byte-Exact `MIND-CKP` Format-4 + `MRN-ST01` + `CAR v1` Checkpoint Engine
// ============================================================================

const STATE_BLOCK_MAGIC = UTF8_ENC.encode("MRN-ST01");
const CKP_MAGIC = UTF8_ENC.encode("MIND-CKP");
const WASM_MAGIC_4 = new Uint8Array([0x00, 0x61, 0x73, 0x6d]);
const WASM_MEM_8 = UTF8_ENC.encode("WASM-MEM");

export function cidOf(codecByte, data) {
  const out = new Uint8Array(36);
  out[0] = 0x01; // CIDv1
  out[1] = codecByte; // 0x55 = raw, 0x71 = dag-cbor
  out[2] = 0x12; // sha2-256
  out[3] = 0x20; // 32 bytes
  out.set(sha256(data), 4);
  return out;
}

export function encodeMrnSt01(schemaVer, schemaId, codeId, payload) {
  if (
    (payload.length >= 4 && bytesEqual(payload.subarray(0, 4), WASM_MAGIC_4)) ||
    (payload.length >= 8 && bytesEqual(payload.subarray(0, 8), WASM_MEM_8))
  ) {
    throw new MindVmError("StateError", "RawMemoryDumpProhibited", "state refused: raw Wasm or linear-memory dump prohibited (MC-6.10)");
  }
  if (payload.length > 15 * 1024) {
    throw new MindVmError("StateError", "StatePayloadTooLarge", "state refused: payload exceeds 15360 limit");
  }
  const sidBytes = UTF8_ENC.encode(schemaId);
  const cidBytes = UTF8_ENC.encode(codeId);
  const valWireLen = 1 + 4 + payload.length;
  const out = new Uint8Array(8 + 2 + 4 + sidBytes.length + 4 + cidBytes.length + 4 + valWireLen);
  const dv = new DataView(out.buffer);
  let p = 0;
  out.set(STATE_BLOCK_MAGIC, p); p += 8;
  dv.setUint16(p, schemaVer, true); p += 2;
  dv.setUint32(p, sidBytes.length, true); p += 4;
  out.set(sidBytes, p); p += sidBytes.length;
  dv.setUint32(p, cidBytes.length, true); p += 4;
  out.set(cidBytes, p); p += cidBytes.length;
  dv.setUint32(p, valWireLen, true); p += 4;
  out[p++] = 0x05; // canonical Bytes tag
  dv.setUint32(p, payload.length, true); p += 4;
  out.set(payload, p);
  return out;
}

export function decodeMrnSt01(bytes) {
  if (bytes.length < 22 || !bytesEqual(bytes.subarray(0, 8), STATE_BLOCK_MAGIC)) {
    throw new MindVmError("StateError", "CorruptStateBlock", "state refused: corrupt MRN-ST01 block");
  }
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const schemaVer = dv.getUint16(8, true);
  let p = 10;
  const readStr = () => {
    if (p + 4 > bytes.length) throw new MindVmError("StateError", "CorruptStateBlock", "truncated MRN-ST01");
    const len = dv.getUint32(p, true); p += 4;
    if (len > 256 || p + len > bytes.length) throw new MindVmError("StateError", "CorruptStateBlock", "bad MRN-ST01 str");
    const s = UTF8_DEC.decode(bytes.subarray(p, p + len));
    p += len;
    return s;
  };
  const schemaId = readStr();
  const codeId = readStr();
  if (p + 4 > bytes.length) throw new MindVmError("StateError", "CorruptStateBlock", "truncated wire len");
  const wireLen = dv.getUint32(p, true); p += 4;
  if (p + wireLen !== bytes.length || wireLen < 5 || bytes[p] !== 0x05) {
    throw new MindVmError("StateError", "CorruptStateBlock", "MRN-ST01 wire length mismatch");
  }
  p += 1;
  const innerLen = dv.getUint32(p, true); p += 4;
  if (p + innerLen !== bytes.length) {
    throw new MindVmError("StateError", "CorruptStateBlock", "MRN-ST01 inner length mismatch");
  }
  const payload = new Uint8Array(bytes.subarray(p, p + innerLen));
  return { schemaVer, schemaId, codeId, payload };
}

export function encodeMindCkpManifest({ contract, contractVersion = 1, schema, epoch, sequence, stateCid, resources = ["blockstore"], needs = [] }) {
  const out = [];
  const put = (b) => { for (let i = 0; i < b.length; i++) out.push(b[i]); };
  const putU16 = (v) => { out.push(v & 0xff, (v >>> 8) & 0xff); };
  const putU64 = (vBig) => {
    let v = BigInt.asUintN(64, BigInt(vBig));
    for (let i = 0; i < 8; i++) { out.push(Number(v & 0xffn)); v >>= 8n; }
  };
  const putLabel = (s) => {
    const b = UTF8_ENC.encode(s);
    if (b.length > 32) throw new MindVmError("StateError", "InvalidLabel", `label too long: ${s}`);
    out.push(b.length);
    put(b);
  };

  put(CKP_MAGIC);
  putU16(4); // FORMAT = 4
  putLabel(contract);
  putU16(contractVersion);
  putU16(schema);
  putU64(epoch);
  putU64(sequence);
  put(stateCid);
  out.push(resources.length, needs.length, 0, 0, 0); // counts: [resources, needs, effects, clients, outbox]
  putU64(0n); // inbox
  putU64(0n); // sent
  for (const r of resources) putLabel(r);
  for (const n of needs) {
    putLabel(n.binding);
    putLabel(n.interface);
    out.push(n.major & 0xff);
    putLabel(n.resource);
    out.push(n.mode === "Degrade" ? 1 : 0);
  }
  return new Uint8Array(out);
}

export function decodeMindCkpManifest(bytes) {
  if (bytes.length < 70 || !bytesEqual(bytes.subarray(0, 8), CKP_MAGIC)) {
    throw new MindVmError("StateError", "Format", "checkpoint manifest format invalid");
  }
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let p = 8;
  const fmt = dv.getUint16(p, true); p += 2;
  if (fmt !== 4) {
    throw new MindVmError("StateError", "Version", `checkpoint format version ${fmt} unsupported; expected 4 (MC-12.4)`);
  }
  const readLabel = () => {
    const len = bytes[p++];
    if (len > 32 || p + len > bytes.length) throw new MindVmError("StateError", "Format", "invalid label");
    const s = UTF8_DEC.decode(bytes.subarray(p, p + len));
    p += len;
    return s;
  };
  const contract = readLabel();
  const contractVersion = dv.getUint16(p, true); p += 2;
  const schema = dv.getUint16(p, true); p += 2;
  const epoch = dv.getBigUint64(p, true); p += 8;
  const sequence = dv.getBigUint64(p, true); p += 8;
  const stateCid = new Uint8Array(bytes.subarray(p, p + 36)); p += 36;
  const resCount = bytes[p++], needCount = bytes[p++], effCount = bytes[p++], cliCount = bytes[p++], outCount = bytes[p++];
  const inbox = dv.getBigUint64(p, true); p += 8;
  const sent = dv.getBigUint64(p, true); p += 8;
  const resources = [];
  for (let i = 0; i < resCount; i++) resources.push(readLabel());
  const needs = [];
  for (let i = 0; i < needCount; i++) {
    const binding = readLabel();
    const iface = readLabel();
    const major = bytes[p++];
    const resource = readLabel();
    const modeByte = bytes[p++];
    needs.push({ binding, interface: iface, major, resource, mode: modeByte === 1 ? "Degrade" : "Refuse" });
  }
  // Skip effects/clients/outbox if present
  for (let i = 0; i < effCount; i++) {
    p += 8 + 1;
    readLabel();
    const k = bytes[p++];
    if (k === 1) { const nl = bytes[p++]; p += nl + 8 + 36; }
  }
  for (let i = 0; i < cliCount; i++) { readLabel(); p += 24; }
  for (let i = 0; i < outCount; i++) { p += 8; readLabel(); readLabel(); }
  if (p !== bytes.length) {
    throw new MindVmError("StateError", "Format", "trailing bytes in MIND-CKP manifest");
  }
  return { contract, contractVersion, schema, epoch, sequence, stateCid, resources, needs, inbox, sent };
}

function cborHead(out, major, valueBig) {
  const m = (major << 5) & 0xe0;
  const v = BigInt(valueBig);
  if (v <= 23n) out.push(m | Number(v));
  else if (v <= 0xffn) out.push(m | 24, Number(v));
  else if (v <= 0xffffn) out.push(m | 25, Number((v >> 8n) & 0xffn), Number(v & 0xffn));
  else if (v <= 0xffffffffn) {
    out.push(m | 26, Number((v >> 24n) & 0xffn), Number((v >> 16n) & 0xffn), Number((v >> 8n) & 0xffn), Number(v & 0xffn));
  } else {
    out.push(m | 27);
    for (let s = 56n; s >= 0n; s -= 8n) out.push(Number((v >> s) & 0xffn));
  }
}

function cborText(out, s) {
  const b = UTF8_ENC.encode(s);
  cborHead(out, 3, b.length);
  for (let i = 0; i < b.length; i++) out.push(b[i]);
}

function cborLink(out, cid36) {
  cborHead(out, 6, 42);
  cborHead(out, 2, 37);
  out.push(0x00);
  for (let i = 0; i < 36; i++) out.push(cid36[i]);
}

function readVarint(bytes, st) {
  let val = 0n, shift = 0n;
  for (let i = 0; i < 9; i++) {
    if (st.pos >= bytes.length) throw new MindVmError("StateError", "Car", "truncated CAR varint");
    const b = bytes[st.pos++];
    val |= BigInt(b & 0x7f) << shift;
    if ((b & 0x80) === 0) {
      if (b === 0 && i > 0) throw new MindVmError("StateError", "Car", "non-canonical CAR varint");
      return Number(val);
    }
    shift += 7n;
  }
  throw new MindVmError("StateError", "Car", "CAR varint overflow");
}

function writeVarint(out, n) {
  let v = BigInt(n);
  do {
    let b = Number(v & 0x7fn);
    v >>= 7n;
    if (v > 0n) b |= 0x80;
    out.push(b);
  } while (v > 0n);
}

export class MemBlockStore {
  constructor() {
    this.blocks = new Map(); // hex(cid36) -> Uint8Array
    this.heads = new Map();  // name -> { version: BigInt, root: Uint8Array(36) | null }
  }

  putRaw(data) {
    const u8 = data instanceof Uint8Array ? new Uint8Array(data) : new Uint8Array(data);
    const cid = cidOf(0x55, u8);
    this.blocks.set(hexFromBytes(cid), u8);
    return cid;
  }

  putCodec(codecByte, data) {
    const u8 = data instanceof Uint8Array ? new Uint8Array(data) : new Uint8Array(data);
    const cid = cidOf(codecByte, u8);
    this.blocks.set(hexFromBytes(cid), u8);
    return cid;
  }

  getBlock(cid36) {
    const b = this.blocks.get(hexFromBytes(cid36));
    if (!b) throw new MindVmError("StateError", "NotFound", "CAS block not found");
    if (!bytesEqual(cidOf(cid36[1], b), cid36)) {
      throw new MindVmError("StateError", "Corrupt", "CAS block CID digest mismatch");
    }
    return b;
  }

  snapshotPair(nameA, nameB) {
    const a = this.heads.get(nameA) || { version: 0n, root: null };
    const b = this.heads.get(nameB) || { version: 0n, root: null };
    return [a, b];
  }

  commitPair(nameA, nameB, expectedVer, rootA, rootB) {
    const [a, b] = this.snapshotPair(nameA, nameB);
    if (a.version !== BigInt(expectedVer) || b.version !== BigInt(expectedVer)) {
      throw new MindVmError("StateError", "Fenced", "state refused: stale instance epoch fenced by newer commit (MC-6.12)");
    }
    const next = BigInt(expectedVer) + 1n;
    this.heads.set(nameA, { version: next, root: new Uint8Array(rootA) });
    this.heads.set(nameB, { version: next, root: new Uint8Array(rootB) });
    return next;
  }
}

export class CheckpointSession {
  constructor(storeName, epoch, sequence, restoredPayload) {
    this.storeName = storeName;
    this.epoch = BigInt(epoch);
    this.sequence = BigInt(sequence);
    this.restoredPayload = restoredPayload;
  }

  static open(store, storeName, mappManifest, heldBindings) {
    if (!mappManifest.stateSchema) {
      throw new MindVmError("StateError", "MissingSchemaInManifest", "state refused: package manifest declares no state_schema");
    }
    const mName = `checkpoint/${storeName}`;
    const sName = `checkpoint/${storeName}/state`;
    const [mh, sh] = store.snapshotPair(mName, sName);
    if (!mh.root && !sh.root && mh.version === sh.version) {
      return new CheckpointSession(storeName, mh.version, 0n, null);
    }
    if (!mh.root || !sh.root || mh.version !== sh.version) {
      throw new MindVmError("StateError", "Inconsistent", "checkpoint root pair inconsistent");
    }
    const ckp = decodeMindCkpManifest(store.getBlock(mh.root));
    if (ckp.contract !== mappManifest.appId || ckp.contractVersion !== 1) {
      throw new MindVmError("StateError", "Contract", "checkpoint contract mismatch");
    }
    if (ckp.schema !== mappManifest.stateSchema.version) {
      throw new MindVmError("StateError", "Schema", "checkpoint schema version mismatch");
    }
    if (!bytesEqual(ckp.stateCid, sh.root) || (ckp.epoch !== mh.version && mh.version !== 1n)) {
      throw new MindVmError("StateError", "Inconsistent", "checkpoint state root/epoch mismatch");
    }
    for (const need of ckp.needs) {
      if (need.mode === "Refuse" && !heldBindings.includes(need.binding)) {
        throw new MindVmError(
          "StateError",
          "UnmetRefuseNeed",
          `state refused: unmet required Need \`${need.binding}\` with mode Refuse on restore (MC-6.11)`
        );
      }
    }
    const st = decodeMrnSt01(store.getBlock(ckp.stateCid));
    if (st.schemaVer !== mappManifest.stateSchema.version) {
      throw new MindVmError("StateError", "Schema", "MRN-ST01 schema version mismatch");
    }
    if (st.schemaId !== mappManifest.stateSchema.schemaId) {
      throw new MindVmError(
        "StateError",
        "SchemaIdMismatch",
        `state refused: SchemaID mismatch (expected \`${mappManifest.stateSchema.schemaId}\`, found \`${st.schemaId}\`)`
      );
    }
    return new CheckpointSession(storeName, mh.version, ckp.sequence, st.payload);
  }

  commit(store, mappManifest, payload) {
    if (!mappManifest.stateSchema) {
      throw new MindVmError("StateError", "MissingSchemaInManifest", "state refused: package manifest declares no state_schema");
    }
    const stBlock = encodeMrnSt01(
      mappManifest.stateSchema.version,
      mappManifest.stateSchema.schemaId,
      mappManifest.moduleCodeId,
      payload
    );
    const stateCid = store.putRaw(stBlock);
    const nextSeq = this.sequence + 1n;
    const nextEpoch = this.epoch + 1n;
    const ckpBytes = encodeMindCkpManifest({
      contract: mappManifest.appId,
      contractVersion: 1,
      schema: mappManifest.stateSchema.version,
      epoch: nextEpoch,
      sequence: nextSeq,
      stateCid,
      resources: ["blockstore"],
      needs: mappManifest.requiredNeeds,
    });
    const manifestCid = store.putRaw(ckpBytes);
    const mName = `checkpoint/${this.storeName}`;
    const sName = `checkpoint/${this.storeName}/state`;
    const committed = store.commitPair(mName, sName, this.epoch, manifestCid, stateCid);
    this.epoch = committed;
    this.sequence = nextSeq;
    this.restoredPayload = new Uint8Array(payload);
    return committed;
  }
}

export function exportCheckpointCar(store, storeName) {
  const mName = `checkpoint/${storeName}`;
  const sName = `checkpoint/${storeName}/state`;
  const [mh, sh] = store.snapshotPair(mName, sName);
  if (!mh.root || !sh.root || mh.version < 1n || sh.version < 1n) {
    throw new MindVmError("StateError", "Car", `checkpoint \`${storeName}\` has no committed roots to export`);
  }
  const manifestBlock = store.getBlock(mh.root);
  const stateBlock = store.getBlock(sh.root);

  // Canonical DAG-CBOR names node: `{"v": 1, "names": [[mName, ver, mRoot], [sName, ver, sRoot]]}`
  const namesArr = [];
  cborHead(namesArr, 5, 2);
  cborText(namesArr, "v");
  cborHead(namesArr, 0, 1);
  cborText(namesArr, "names");
  cborHead(namesArr, 4, 2);
  for (const [nm, head] of [[mName, mh], [sName, sh]]) {
    cborHead(namesArr, 4, 3);
    cborText(namesArr, nm);
    cborHead(namesArr, 0, head.version);
    cborLink(namesArr, head.root);
  }
  const namesNode = new Uint8Array(namesArr);
  const namesCid = cidOf(0x71, namesNode); // DagCbor

  // Canonical CAR v1 header: `{"roots": [namesCid], "version": 1}`
  const headArr = [];
  cborHead(headArr, 5, 2);
  cborText(headArr, "roots");
  cborHead(headArr, 4, 1);
  cborLink(headArr, namesCid);
  cborText(headArr, "version");
  cborHead(headArr, 0, 1);
  const headBytes = new Uint8Array(headArr);

  const carOut = [];
  writeVarint(carOut, headBytes.length);
  for (const b of headBytes) carOut.push(b);

  const writeSection = (cid, blk) => {
    writeVarint(carOut, cid.length + blk.length);
    for (const b of cid) carOut.push(b);
    for (const b of blk) carOut.push(b);
  };
  writeSection(namesCid, namesNode);
  writeSection(mh.root, manifestBlock);
  writeSection(sh.root, stateBlock);

  return new Uint8Array(carOut);
}

function readCborHead(bytes, st) {
  if (st.pos >= bytes.length) throw new MindVmError("StateError", "Car", "truncated CBOR");
  const first = bytes[st.pos++];
  const major = first >>> 5;
  const info = first & 31;
  let val = 0n;
  if (info <= 23) val = BigInt(info);
  else if (info === 24) val = BigInt(bytes[st.pos++]);
  else if (info === 25) { val = (BigInt(bytes[st.pos]) << 8n) | BigInt(bytes[st.pos + 1]); st.pos += 2; }
  else if (info === 26) {
    val = (BigInt(bytes[st.pos]) << 24n) | (BigInt(bytes[st.pos + 1]) << 16n) |
          (BigInt(bytes[st.pos + 2]) << 8n) | BigInt(bytes[st.pos + 3]);
    st.pos += 4;
  } else if (info === 27) {
    for (let i = 0; i < 8; i++) val = (val << 8n) | BigInt(bytes[st.pos++]);
  } else {
    throw new MindVmError("StateError", "Car", "unsupported CBOR additional info");
  }
  return { major, val };
}

function readCborText(bytes, st) {
  const h = readCborHead(bytes, st);
  if (h.major !== 3) throw new MindVmError("StateError", "Car", "expected CBOR text");
  const len = Number(h.val);
  const s = UTF8_DEC.decode(bytes.subarray(st.pos, st.pos + len));
  st.pos += len;
  return s;
}

function readCborLink(bytes, st) {
  const tag = readCborHead(bytes, st);
  if (tag.major !== 6 || tag.val !== 42n) throw new MindVmError("StateError", "Car", "expected CBOR tag 42 link");
  const bs = readCborHead(bytes, st);
  if (bs.major !== 2 || bs.val !== 37n || bytes[st.pos] !== 0x00) {
    throw new MindVmError("StateError", "Car", "expected 37-byte CIDv1 link");
  }
  st.pos += 1;
  const cid = new Uint8Array(bytes.subarray(st.pos, st.pos + 36));
  st.pos += 36;
  return cid;
}

export function importCheckpointCar(store, rawCarBytes, targetStoreName) {
  const carBytes = rawCarBytes instanceof Uint8Array ? rawCarBytes : new Uint8Array(rawCarBytes);
  const st = { pos: 0 };
  const headLen = readVarint(carBytes, st);
  const headBytes = carBytes.subarray(st.pos, st.pos + headLen);
  st.pos += headLen;

  // Parse header `{"roots": [namesCid], "version": 1}`
  const hst = { pos: 0 };
  const hm = readCborHead(headBytes, hst);
  if (hm.major !== 5 || hm.val !== 2n) throw new MindVmError("StateError", "Car", "invalid CAR v1 header");
  if (readCborText(headBytes, hst) !== "roots") throw new MindVmError("StateError", "Car", "expected CAR roots key");
  const ra = readCborHead(headBytes, hst);
  if (ra.major !== 4 || ra.val !== 1n) throw new MindVmError("StateError", "Car", "expected 1 CAR root");
  const namesRootCid = readCborLink(headBytes, hst);
  if (readCborText(headBytes, hst) !== "version") throw new MindVmError("StateError", "Car", "expected CAR version key");
  const ver = readCborHead(headBytes, hst);
  if (ver.major !== 0 || ver.val !== 1n || hst.pos !== headBytes.length) {
    throw new MindVmError("StateError", "Car", "unsupported CAR version");
  }

  const readSection = () => {
    if (st.pos >= carBytes.length) return null;
    const secLen = readVarint(carBytes, st);
    if (secLen < 36 || st.pos + secLen > carBytes.length) {
      throw new MindVmError("StateError", "Car", "truncated CAR section");
    }
    const cid = new Uint8Array(carBytes.subarray(st.pos, st.pos + 36));
    const blk = new Uint8Array(carBytes.subarray(st.pos + 36, st.pos + secLen));
    st.pos += secLen;
    if (!bytesEqual(cidOf(cid[1], blk), cid)) {
      throw new MindVmError("StateError", "Car", "CAR block CID SHA-256 mismatch");
    }
    return { cid, blk };
  };

  const sec0 = readSection();
  if (!sec0 || !bytesEqual(sec0.cid, namesRootCid)) {
    throw new MindVmError("StateError", "Car", "CAR first section does not match names root CID");
  }
  const nst = { pos: 0 };
  const nm = readCborHead(sec0.blk, nst);
  if (nm.major !== 5 || nm.val !== 2n || readCborText(sec0.blk, nst) !== "v") {
    throw new MindVmError("StateError", "Car", "invalid names node");
  }
  const nv = readCborHead(sec0.blk, nst);
  if (nv.major !== 0 || nv.val !== 1n || readCborText(sec0.blk, nst) !== "names") {
    throw new MindVmError("StateError", "Car", "unsupported names node schema");
  }
  const nc = readCborHead(sec0.blk, nst);
  if (nc.major !== 4 || nc.val !== 2n) {
    throw new MindVmError("StateError", "Car", "expected 2 checkpoint names in CAR");
  }
  const foundRoots = [];
  for (let i = 0; i < 2; i++) {
    const tup = readCborHead(sec0.blk, nst);
    if (tup.major !== 4 || tup.val !== 3n) throw new MindVmError("StateError", "Car", "bad named tuple");
    const name = readCborText(sec0.blk, nst);
    const v = readCborHead(sec0.blk, nst);
    const root = readCborLink(sec0.blk, nst);
    foundRoots.push({ name, version: v.val, root });
  }
  if (!foundRoots[0].name.startsWith("checkpoint/") || foundRoots[1].name !== `${foundRoots[0].name}/state`) {
    throw new MindVmError("StateError", "Car", "invalid checkpoint root pair in CAR");
  }

  let blockCount = 0;
  while (true) {
    const sec = readSection();
    if (!sec) break;
    store.putCodec(sec.cid[1], sec.blk);
    blockCount++;
  }

  const mTarget = `checkpoint/${targetStoreName}`;
  const sTarget = `checkpoint/${targetStoreName}/state`;
  const [curM, curS] = store.snapshotPair(mTarget, sTarget);
  let newVer;
  if (curM.root && curS.root && curM.version === curS.version &&
      bytesEqual(curM.root, foundRoots[0].root) && bytesEqual(curS.root, foundRoots[1].root)) {
    newVer = curM.version;
  } else if (!curM.root && !curS.root && curM.version === curS.version) {
    newVer = store.commitPair(mTarget, sTarget, curM.version, foundRoots[0].root, foundRoots[1].root);
  } else {
    throw new MindVmError("StateError", "Car", `destination checkpoint \`${targetStoreName}\` already holds conflicting live roots`);
  }

  return { storeName: targetStoreName, version: newVer, blocks: blockCount, bytes: carBytes.length };
}

// ============================================================================
// 7. Virtual Directory FS Backend & End-to-End `.mapp` v1 Execution via WebAssembly
// ============================================================================

export class MemFsBackend {
  constructor(numMounts = 0) {
    this.dirs = Array.from({ length: numMounts }, () => new Map());
  }
  insertFile(mountIdx, relPath, data) {
    const u8 = data instanceof Uint8Array ? new Uint8Array(data) : UTF8_ENC.encode(String(data));
    this.dirs[mountIdx].set(relPath, u8);
  }
  getFile(mountIdx, relPath) {
    return this.dirs[mountIdx]?.get(relPath) ?? null;
  }
  readFile(mountIdx, relPath) {
    const d = this.dirs[mountIdx];
    if (!d || !d.has(relPath)) return { ok: false, err: ERR_NOT_FOUND };
    return { ok: true, data: d.get(relPath) };
  }
  writeFile(mountIdx, relPath, data) {
    const d = this.dirs[mountIdx];
    if (!d) return { ok: false, err: ERR_NOT_FOUND };
    d.set(relPath, new Uint8Array(data));
    return { ok: true };
  }
  listDir(mountIdx, relPath) {
    const d = this.dirs[mountIdx];
    if (!d) return { ok: false, err: ERR_NOT_FOUND };
    const prefix = relPath.length === 0 ? "" : `${relPath}/`;
    const names = new Set();
    for (const p of d.keys()) {
      if (p.startsWith(prefix)) {
        const rest = p.slice(prefix.length);
        const first = rest.split("/")[0];
        if (first) names.add(first);
      }
    }
    return { ok: true, listing: Array.from(names).sort().join("\n") };
  }
}

export function defaultLaunchPlan() {
  return {
    args: [],
    mounts: [], // [{ alias: "docs", mode: "ReadOnly" | "ReadWrite" }]
    storeName: null,
    allowConsole: true,
    allowUi: false,
    allowClock: true,
    deterministicClockNs: 1000000000n,
    wallClockUtcS: 1797206400n,
    netAllowlist: [],
    initialUiEvents: [],
    limits: {
      fuelLimit: 5000000n,
      maxMemoryPages: 64,
      maxCallDepth: 128,
      maxHandles: 64,
    },
  };
}

function heldNeedBindings(plan) {
  const out = [];
  if (plan.allowConsole) out.push("console");
  if (plan.allowUi) out.push("ui");
  if (plan.allowClock) out.push("clock");
  if (plan.storeName) out.push("store");
  if (plan.netAllowlist && plan.netAllowlist.length > 0) out.push("net");
  for (const m of plan.mounts) out.push(m.alias);
  return out;
}

export async function executeMappPackage(mappBytes, {
  expectedPubkey = null,
  plan = defaultLaunchPlan(),
  fsBackend = new MemFsBackend(0),
  store = null,
  revokeRootBeforeCall = false,
} = {}) {
  const pkg = parseAndVerifyMapp(mappBytes, expectedPubkey);

  const held = heldNeedBindings(plan);
  for (const need of pkg.manifest.requiredNeeds) {
    if (need.mode === "Refuse" && !held.includes(need.binding)) {
      throw new MindVmError(
        "LaunchError",
        "UnmetRequiredNeed",
        `launch refused: required Need \`${need.binding}\` (mode Refuse) not granted in LaunchPlan (MC-3.1)`
      );
    }
  }

  const effectivePages = Math.min(pkg.manifest.maxMemoryPages, plan.limits.maxMemoryPages);
  const effectiveFuel = pkg.manifest.fuelLimit < BigInt(plan.limits.fuelLimit)
    ? pkg.manifest.fuelLimit
    : BigInt(plan.limits.fuelLimit);

  // Validate EVERY component in Section 0x02 before executing anything (`RFC 002 §3.3`)
  let entryInstrumented = null;
  for (const comp of pkg.components) {
    const inst = validateAndInstrumentWasm(
      comp.wasmBytes,
      effectivePages,
      effectiveFuel,
      plan.limits.maxCallDepth ?? 128
    );
    if (comp.name === pkg.manifest.entryComponent) {
      entryInstrumented = inst;
    }
  }

  let ckpSession = null;
  if (plan.storeName && store && pkg.manifest.stateSchema) {
    ckpSession = CheckpointSession.open(store, plan.storeName, pkg.manifest, held);
  }

  const caps = new HostCapTable(plan.limits.maxHandles ?? 64);
  const rootHandle = caps.mint(1, "AppCaps", 0);
  if (revokeRootBeforeCall) caps.revoke(rootHandle);

  const windows = [];
  const marainIsos = [];
  const consoleChunks = [];
  let consoleBytesTotal = 0;
  let auditRefusals = 0;

  let wasmInstance = null;

  const getMem = () => {
    const mem = wasmInstance.exports.memory;
    if (!mem) throw new MindVmError("VmTrap", "MemoryOutOfBounds", "vm trap: out-of-bounds linear memory access");
    return new Uint8Array(mem.buffer);
  };

  const memSlice = (ptr, len) => {
    if (ptr < 0 || len < 0) throw new MindVmError("VmTrap", "MemoryOutOfBounds", "vm trap: out-of-bounds linear memory access");
    const mem = getMem();
    if (ptr + len > mem.length) throw new MindVmError("VmTrap", "MemoryOutOfBounds", "vm trap: out-of-bounds linear memory access");
    return mem.subarray(ptr, ptr + len);
  };

  const memStr = (ptr, len) => {
    const s = memSlice(ptr, len);
    try {
      return { ok: true, value: UTF8_DEC.decode(s) };
    } catch {
      return { ok: false, err: ERR_INVALID };
    }
  };

  const chargeHostFuel = (cost = 10n) => {
    const fg = wasmInstance.exports.__mind_fuel;
    const cur = BigInt.asUintN(64, fg.value);
    if (cur < cost) {
      throw new MindVmError("VmTrap", "OutOfFuel", "vm trap: deterministic instruction fuel exhausted (MC-5.1)");
    }
    fg.value = BigInt.asIntN(64, cur - cost);
  };

  const importObject = {
    "mind:app@1.0": {
      cap_close(h) {
        chargeHostFuel();
        caps.close(h, 1);
        return 0;
      },
    },
    "mind:console@1.0": {
      log(h, ptr, len) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (!plan.allowConsole) { auditRefusals++; return ERR_DENIED; }
        if (len > 65536) return ERR_TOO_LARGE;
        const data = new Uint8Array(memSlice(ptr, len));
        if (consoleBytesTotal + data.length > 262144) return ERR_TOO_LARGE;
        consoleChunks.push(data);
        consoleBytesTotal += data.length;
        return data.length;
      },
      arg_count(h) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        return plan.args.length;
      },
      arg_read(h, idx, dstPtr, dstCap) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (idx < 0 || idx >= plan.args.length) return ERR_NOT_FOUND;
        const ab = UTF8_ENC.encode(plan.args[idx]);
        if (ab.length > dstCap) return ERR_TOO_LARGE;
        memSlice(dstPtr, ab.length).set(ab);
        return ab.length;
      },
    },
    "mind:fs@1.0": {
      scope_open(h, aliasPtr, aliasLen, writable) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        const al = memStr(aliasPtr, aliasLen);
        if (!al.ok) return BigInt(al.err);
        const wantWrite = writable !== 0;
        const idx = plan.mounts.findIndex((m) => m.alias === al.value);
        if (idx < 0) { auditRefusals++; return BigInt(ERR_DENIED); }
        const grant = plan.mounts[idx];
        if (wantWrite && grant.mode === "ReadOnly") { auditRefusals++; return BigInt(ERR_READ_ONLY); }
        return BigInt.asIntN(64, caps.mint(1, wantWrite ? "FsWriteScope" : "FsReadScope", idx, 10000n));
      },
      asset_read(h, pathPtr, pathLen, dstPtr, dstCap) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        const ps = memStr(pathPtr, pathLen);
        if (!ps.ok) return ps.err;
        memSlice(dstPtr, dstCap);
        const clean = sanitizeRelPath(ps.value, false);
        if (!clean.ok) { auditRefusals++; return clean.err; }
        const asset = pkg.assets.find((a) => a.path === clean.value);
        if (!asset) return ERR_NOT_FOUND;
        if (asset.data.length > dstCap) return ERR_TOO_LARGE;
        memSlice(dstPtr, asset.data.length).set(asset.data);
        return asset.data.length;
      },
      read_file(scope, pathPtr, pathLen, dstPtr, dstCap) {
        chargeHostFuel();
        const { mountIdx } = caps.validateFs(scope, 1, 1n);
        const ps = memStr(pathPtr, pathLen);
        if (!ps.ok) return ps.err;
        memSlice(dstPtr, dstCap);
        const clean = sanitizeRelPath(ps.value, false);
        if (!clean.ok) { auditRefusals++; return clean.err; }
        const res = fsBackend.readFile(mountIdx, clean.value);
        if (!res.ok) {
          if (res.err === ERR_DENIED || res.err === ERR_PATH_TRAVERSAL) auditRefusals++;
          return res.err;
        }
        if (res.data.length > dstCap) return ERR_TOO_LARGE;
        memSlice(dstPtr, res.data.length).set(res.data);
        return res.data.length;
      },
      write_file(scope, pathPtr, pathLen, srcPtr, srcLen) {
        chargeHostFuel();
        const { mountIdx, writable } = caps.validateFs(scope, 1, 1n);
        const ps = memStr(pathPtr, pathLen);
        if (!ps.ok) return ps.err;
        const data = new Uint8Array(memSlice(srcPtr, srcLen));
        if (!writable) { auditRefusals++; return ERR_READ_ONLY; }
        const clean = sanitizeRelPath(ps.value, false);
        if (!clean.ok) { auditRefusals++; return clean.err; }
        const res = fsBackend.writeFile(mountIdx, clean.value, data);
        if (!res.ok) {
          if (res.err === ERR_READ_ONLY || res.err === ERR_DENIED || res.err === ERR_PATH_TRAVERSAL) auditRefusals++;
          return res.err;
        }
        return data.length;
      },
      list_dir(scope, pathPtr, pathLen, dstPtr, dstCap) {
        chargeHostFuel();
        const { mountIdx } = caps.validateFs(scope, 1, 1n);
        const ps = memStr(pathPtr, pathLen);
        if (!ps.ok) return ps.err;
        memSlice(dstPtr, dstCap);
        const clean = sanitizeRelPath(ps.value, true);
        if (!clean.ok) { auditRefusals++; return clean.err; }
        const res = fsBackend.listDir(mountIdx, clean.value);
        if (!res.ok) return res.err;
        const lb = UTF8_ENC.encode(res.listing);
        if (lb.length > dstCap) return ERR_TOO_LARGE;
        memSlice(dstPtr, lb.length).set(lb);
        return lb.length;
      },
    },
    "mind:store@1.0": {
      open(h) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (!plan.storeName || !ckpSession) { auditRefusals++; return BigInt(ERR_DENIED); }
        return BigInt.asIntN(64, caps.mint(1, "StoreCap", 0, 10000n));
      },
      load_state(stCap, dstPtr, dstCap) {
        chargeHostFuel();
        caps.validate(stCap, 1, "StoreCap", 1n);
        memSlice(dstPtr, dstCap);
        if (!ckpSession) return ERR_STATE;
        if (!ckpSession.restoredPayload) return 0;
        if (ckpSession.restoredPayload.length > dstCap) return ERR_TOO_LARGE;
        memSlice(dstPtr, ckpSession.restoredPayload.length).set(ckpSession.restoredPayload);
        return ckpSession.restoredPayload.length;
      },
      save_state(stCap, srcPtr, srcLen) {
        chargeHostFuel();
        caps.validate(stCap, 1, "StoreCap", 1n);
        const payload = new Uint8Array(memSlice(srcPtr, srcLen));
        if (!ckpSession || !store) return ERR_STATE;
        try {
          const ep = ckpSession.commit(store, pkg.manifest, payload);
          return Number(ep);
        } catch (e) {
          if (e instanceof MindVmError && e.code === "Fenced") { auditRefusals++; return ERR_FENCED; }
          if (e instanceof MindVmError && e.code === "RawMemoryDumpProhibited") { auditRefusals++; return ERR_INVALID; }
          return ERR_STATE;
        }
      },
      epoch(stCap) {
        chargeHostFuel();
        caps.validate(stCap, 1, "StoreCap", 0n);
        return BigInt.asIntN(64, ckpSession ? ckpSession.epoch : 0n);
      },
    },
    "mind:ui@1.0": {
      open_window(h, titlePtr, titleLen, width, height) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (!plan.allowUi) { auditRefusals++; return BigInt(ERR_DENIED); }
        const ts = memStr(titlePtr, titleLen);
        if (!ts.ok) return BigInt(ts.err);
        if (width <= 0 || height <= 0 || windows.length >= 4) return BigInt(ERR_INVALID);
        const canvas = new UiCanvas(ts.value, width, height);
        if (!canvas.pixels) return BigInt(ERR_TOO_LARGE);
        for (const ev of (plan.initialUiEvents || [])) canvas.pushEvent(ev.kind, ev.code);
        const idx = windows.length;
        windows.push(canvas);
        return BigInt.asIntN(64, caps.mint(1, "UiWindow", idx, 100000n));
      },
      clear(win, rgb) {
        chargeHostFuel();
        const idx = caps.validate(win, 1, "UiWindow", 1n);
        windows[idx].clear(rgb);
        return 0;
      },
      fill_rect(win, x, y, w, h, rgb) {
        chargeHostFuel();
        const idx = caps.validate(win, 1, "UiWindow", 1n);
        windows[idx].fillRect(x, y, w, h, rgb);
        return 0;
      },
      draw_text(win, x, y, txtPtr, txtLen, rgb) {
        chargeHostFuel();
        const idx = caps.validate(win, 1, "UiWindow", 1n);
        const ts = memStr(txtPtr, txtLen);
        if (!ts.ok) return ts.err;
        windows[idx].drawText(x, y, ts.value, rgb);
        return 0;
      },
      present(win) {
        chargeHostFuel();
        const idx = caps.validate(win, 1, "UiWindow", 1n);
        windows[idx].present();
        return windows[idx].presents;
      },
      poll_event(win) {
        chargeHostFuel();
        const idx = caps.validate(win, 1, "UiWindow", 1n);
        return BigInt.asIntN(64, windows[idx].pollEvent());
      },
    },
    "mind:net@1.0": {
      connect(h) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        auditRefusals++;
        return BigInt(ERR_DENIED);
      },
      send(flow) {
        chargeHostFuel();
        caps.validate(flow, 1, "NetFlow", 1n);
        return ERR_DENIED;
      },
      recv(flow) {
        chargeHostFuel();
        caps.validate(flow, 1, "NetFlow", 1n);
        return ERR_DENIED;
      },
    },
    "mind:clock@1.0": {
      monotonic_ns(h) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (!plan.allowClock) { auditRefusals++; return BigInt(ERR_DENIED); }
        return BigInt.asIntN(64, plan.deterministicClockNs ?? 1000000000n);
      },
      wall_utc_s(h) {
        chargeHostFuel();
        caps.validate(h, 1, "AppCaps", 0n);
        if (!plan.allowClock) { auditRefusals++; return BigInt(ERR_DENIED); }
        return BigInt.asIntN(64, plan.wallClockUtcS ?? 1797206400n);
      },
    },
    "mind:host@1.0": {
      charge_fuel(cost) {
        chargeHostFuel(10n + BigInt.asUintN(64, cost));
      },
      trap_code(_code, ptr, len) {
        const ms = memStr(ptr, len);
        throw new MindVmError("VmTrap", "GuestTrap", `vm trap: ${ms.ok ? ms.value : "MarainTrap"}`);
      },
      iso_new(valWord) {
        chargeHostFuel();
        const idx = marainIsos.length;
        marainIsos.push(BigInt.asIntN(64, valWord));
        return BigInt.asIntN(64, caps.mint(1, "MarainIso", idx, 1n));
      },
      iso_read(isoH) {
        chargeHostFuel();
        const idx = caps.validate(isoH, 1, "MarainIso", 0n);
        if (marainIsos[idx] === null) {
          throw new MindVmError("VmTrap", "StaleGeneration", "vm trap: stale capability handle generation after close (MC-3.4)");
        }
        return marainIsos[idx];
      },
      iso_into(isoH) {
        chargeHostFuel();
        const idx = caps.validate(isoH, 1, "MarainIso", 0n);
        caps.close(isoH, 1);
        const v = marainIsos[idx];
        marainIsos[idx] = null;
        return v;
      },
      iso_drop(isoH) {
        chargeHostFuel();
        const idx = caps.validate(isoH, 1, "MarainIso", 0n);
        caps.close(isoH, 1);
        marainIsos[idx] = null;
      },
      cap_invoke() {
        chargeHostFuel();
        auditRefusals++;
        return BigInt(ERR_IO);
      },
      perform_effect() {
        throw new MindVmError("VmTrap", "GuestTrap", "vm trap: unhandled Marain effect");
      },
      push_handler() { chargeHostFuel(); },
      pop_handler() { chargeHostFuel(); },
    },
  };

  const instantiated = await WebAssembly.instantiate(entryInstrumented.instrumentedWasm, importObject);
  wasmInstance = instantiated.instance;

  const entryFn = wasmInstance.exports[pkg.manifest.entryExport];
  if (typeof entryFn !== "function") {
    throw new MindVmError("VmError", "MissingExport", `wasm refused: missing export \`${pkg.manifest.entryExport}\``);
  }

  let rawRet;
  try {
    rawRet = entryFn.length === 0 ? entryFn() : entryFn(BigInt.asIntN(64, rootHandle));
  } catch (err) {
    if (err instanceof MindVmError) throw err;
    const trapCode = wasmInstance.exports.__mind_trap?.value ?? 0;
    if (trapCode === 1) {
      throw new MindVmError("VmTrap", "OutOfFuel", "vm trap: deterministic instruction fuel exhausted (MC-5.1)");
    }
    if (trapCode === 2) {
      throw new MindVmError("VmTrap", "StackOverflow", "vm trap: call or operand stack depth exceeded (MC-5.1)");
    }
    if (trapCode === 3) {
      throw new MindVmError("VmTrap", "OutOfMemory", "vm trap: linear memory page ceiling exceeded (MC-5.1)");
    }
    throw new MindVmError("VmTrap", "RuntimeTrap", `vm trap: ${err.message || String(err)}`);
  }

  const fuelLeft = BigInt.asUintN(64, wasmInstance.exports.__mind_fuel.value);
  const fuelUsed = effectiveFuel >= fuelLeft ? effectiveFuel - fuelLeft : effectiveFuel;
  const stepsExecuted = BigInt.asUintN(64, wasmInstance.exports.__mind_steps.value);
  const memoryPages = wasmInstance.exports.memory
    ? Math.floor(wasmInstance.exports.memory.buffer.byteLength / 65536)
    : 0;

  let exitCode = 0;
  if (typeof rawRet === "bigint") exitCode = Number(BigInt.asIntN(32, rawRet));
  else if (typeof rawRet === "number") exitCode = rawRet | 0;

  return {
    pkg,
    exitCode,
    returnValue: rawRet,
    fuelUsed,
    stepsExecuted,
    memoryPages,
    consoleOutput: concatBytes(...consoleChunks),
    windows,
    committedEpoch: ckpSession && ckpSession.sequence > 0n ? ckpSession.epoch : null,
    auditRefusals,
  };
}
