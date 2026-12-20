#!/usr/bin/env node
// tools/mindvm-web/cli.mjs (105000-MVM-0006, RFC 002 §5.2):
// Zero-dependency Node.js headless runner & MV-N01..N12 verifier driving the exact same `mindvm.js`
// WebAssembly engine used by `tools/mindvm-web/index.html` in web browsers.

import * as fs from "node:fs";
import * as path from "node:path";
import {
  CANON_F32_NAN,
  CANON_F64_NAN,
  ERR_DENIED,
  ERR_IO,
  ERR_NOT_FOUND,
  ERR_PATH_TRAVERSAL,
  ERR_READ_ONLY,
  ERR_TOO_LARGE,
  HostCapTable,
  MemBlockStore,
  MemFsBackend,
  MindVmError,
  defaultLaunchPlan,
  executeMappPackage,
  exportCheckpointCar,
  hexFromBytes,
  importCheckpointCar,
  parseAndVerifyMapp,
  sanitizeRelPath,
  sha256,
  validateAndInstrumentWasm,
} from "./mindvm.js";

const UTF8_ENC = new TextEncoder();
const UTF8_DEC = new TextDecoder("utf-8", { fatal: false });

class NodeDirFsBackend {
  constructor(mounts) {
    // mounts: [{ alias, rootReal, mode: "ReadOnly" | "ReadWrite" }]
    this.mounts = mounts;
  }

  _resolveSafe(mountIdx, relPath, allowEmpty, createParents) {
    const m = this.mounts[mountIdx];
    if (!m) return { ok: false, err: ERR_NOT_FOUND };
    const clean = sanitizeRelPath(relPath, allowEmpty);
    if (!clean.ok) return clean;
    if (clean.value === "") return { ok: true, full: m.rootReal, mode: m.mode };

    const parts = clean.value.split("/");
    let cur = m.rootReal;
    for (let i = 0; i < parts.length; i++) {
      const next = path.join(cur, parts[i]);
      const isLast = i + 1 === parts.length;
      if (fs.existsSync(next) || (() => { try { fs.lstatSync(next); return true; } catch { return false; } })()) {
        let st;
        try { st = fs.lstatSync(next); } catch { return { ok: false, err: ERR_IO }; }
        if (st.isSymbolicLink()) return { ok: false, err: ERR_PATH_TRAVERSAL };
        if (!isLast && !st.isDirectory()) return { ok: false, err: ERR_NOT_FOUND };
      } else if (!isLast) {
        if (!createParents) return { ok: false, err: ERR_NOT_FOUND };
        try { fs.mkdirSync(next); } catch { return { ok: false, err: ERR_IO }; }
      }
      cur = next;
    }
    const checkTarget = fs.existsSync(cur) ? cur : path.dirname(cur);
    let canon;
    try { canon = fs.realpathSync(checkTarget); } catch { return { ok: false, err: ERR_PATH_TRAVERSAL }; }
    if (canon !== m.rootReal && !canon.startsWith(m.rootReal + path.sep)) {
      return { ok: false, err: ERR_PATH_TRAVERSAL };
    }
    return { ok: true, full: cur, mode: m.mode };
  }

  readFile(mountIdx, relPath) {
    const r = this._resolveSafe(mountIdx, relPath, false, false);
    if (!r.ok) return r;
    let st;
    try { st = fs.lstatSync(r.full); } catch { return { ok: false, err: ERR_NOT_FOUND }; }
    if (st.isSymbolicLink()) return { ok: false, err: ERR_PATH_TRAVERSAL };
    if (!st.isFile()) return { ok: false, err: ERR_NOT_FOUND };
    if (st.size > 4 * 1024 * 1024) return { ok: false, err: ERR_TOO_LARGE };
    try { return { ok: true, data: new Uint8Array(fs.readFileSync(r.full)) }; }
    catch { return { ok: false, err: ERR_IO }; }
  }

  writeFile(mountIdx, relPath, data) {
    const m = this.mounts[mountIdx];
    if (!m) return { ok: false, err: ERR_NOT_FOUND };
    if (m.mode !== "ReadWrite") return { ok: false, err: ERR_READ_ONLY };
    const r = this._resolveSafe(mountIdx, relPath, false, true);
    if (!r.ok) return r;
    try {
      if (fs.lstatSync(r.full).isSymbolicLink()) return { ok: false, err: ERR_PATH_TRAVERSAL };
    } catch { /* file does not exist yet */ }
    try {
      fs.writeFileSync(r.full, data);
      return { ok: true };
    } catch {
      return { ok: false, err: ERR_IO };
    }
  }

  listDir(mountIdx, relPath) {
    const r = this._resolveSafe(mountIdx, relPath, true, false);
    if (!r.ok) return r;
    try {
      const entries = fs.readdirSync(r.full, { withFileTypes: true });
      const names = entries.filter((e) => !e.isSymbolicLink()).map((e) => e.name).sort();
      return { ok: true, listing: names.join("\n") };
    } catch {
      return { ok: false, err: ERR_NOT_FOUND };
    }
  }
}

function parseDirSpec(spec) {
  const eq = spec.indexOf("=");
  if (eq <= 0 || eq + 1 >= spec.length) return null;
  const alias = spec.slice(0, eq);
  let rhs = spec.slice(eq + 1);
  let mode = "ReadOnly";
  if (rhs.endsWith(":rw")) { rhs = rhs.slice(0, -3); mode = "ReadWrite"; }
  else if (rhs.endsWith(":ro")) { rhs = rhs.slice(0, -3); mode = "ReadOnly"; }
  if (!rhs) return null;
  return { alias, hostPath: rhs, mode };
}

function cmdInfo(args) {
  if (args.length !== 1) {
    console.error("Usage: mindvm-web info <pkg.mapp>");
    return 2;
  }
  const bytes = new Uint8Array(fs.readFileSync(args[0]));
  const pkg = parseAndVerifyMapp(bytes, null);
  const entryComp = pkg.components.find((c) => c.name === pkg.manifest.entryComponent);
  const inst = validateAndInstrumentWasm(entryComp.wasmBytes, pkg.manifest.maxMemoryPages);
  const stateTxt = pkg.manifest.stateSchema
    ? `v${pkg.manifest.stateSchema.version}:${pkg.manifest.stateSchema.schemaId}`
    : "NONE";
  const sigTxt = pkg.provenance.signature
    ? `ED25519:${hexFromBytes(pkg.provenance.signature.pubkey)}`
    : "UNSIGNED";
  console.log(`MAPP 1.0 APP=${pkg.manifest.appId} TITLE="${pkg.manifest.title}" VERSION=${pkg.manifest.version}`);
  console.log(`ENTRY=${pkg.manifest.entryComponent}::${pkg.manifest.entryExport} PROFILE=${inst.profile} CODE_ID=${pkg.manifest.moduleCodeId}`);
  console.log(`LIMITS MAX_PAGES=${pkg.manifest.maxMemoryPages} FUEL=${pkg.manifest.fuelLimit} COMPONENTS=${pkg.components.length} ASSETS=${pkg.assets.length} STATE=${stateTxt}`);
  console.log(`ARTIFACT_CID=${hexFromBytes(pkg.provenance.artifactCid)} SIGNATURE=${sigTxt}`);
  return 0;
}

function cmdVerify(args) {
  if (args.length < 1) {
    console.error("Usage: mindvm-web verify <pkg.mapp> [--pubkey <64-hex>]");
    return 2;
  }
  let pubkey = null;
  for (let i = 1; i < args.length; i += 2) {
    if (args[i] === "--pubkey") pubkey = args[i + 1];
    else { console.error(`mindvm-web verify: unknown option ${args[i]}`); return 2; }
  }
  const bytes = new Uint8Array(fs.readFileSync(args[0]));
  const pkg = parseAndVerifyMapp(bytes, pubkey);
  for (const c of pkg.components) {
    validateAndInstrumentWasm(c.wasmBytes, pkg.manifest.maxMemoryPages);
  }
  console.log(`VERIFIED ${args[0]} CID=${hexFromBytes(pkg.provenance.artifactCid)} COMPONENTS=${pkg.components.length} ASSETS=${pkg.assets.length}`);
  return 0;
}

async function cmdRun(args) {
  if (args.length < 1) {
    console.error("Usage: mindvm-web run <pkg.mapp> [--dir alias=/path:ro|rw] [--store <file.car>] [--in-car <in.car>] [--out-car <out.car>] [--ppm <out.ppm>] [--tui] [--pubkey <64-hex>]");
    return 2;
  }
  const mappBytes = new Uint8Array(fs.readFileSync(args[0]));
  const plan = defaultLaunchPlan();
  plan.allowUi = true;

  const nodeMounts = [];
  let inCar = null;
  let outCar = null;
  let storeName = null;
  let ppmOut = null;
  let showTui = false;
  let pubkey = null;

  for (let i = 1; i < args.length; i++) {
    const a = args[i];
    if (a === "--") {
      plan.args.push(...args.slice(i + 1));
      break;
    } else if (a === "--dir") {
      const spec = parseDirSpec(args[++i] || "");
      if (!spec) { console.error("mindvm-web run: invalid --dir"); return 2; }
      if (spec.mode === "ReadWrite" && !fs.existsSync(spec.hostPath)) {
        fs.mkdirSync(spec.hostPath, { recursive: true });
      }
      const st = fs.lstatSync(spec.hostPath);
      if (st.isSymbolicLink() || !st.isDirectory()) {
        console.error(`mindvm-web run refused: mounted root \`${spec.hostPath}\` is a symlink or non-directory (MC-3.1)`);
        return 1;
      }
      const rootReal = fs.realpathSync(spec.hostPath);
      plan.mounts.push({ alias: spec.alias, mode: spec.mode });
      nodeMounts.push({ alias: spec.alias, rootReal, mode: spec.mode });
    } else if (a === "--store") {
      const p = args[++i];
      if (fs.existsSync(p)) inCar = p;
      outCar = p;
      if (!storeName) storeName = "web_state";
    } else if (a === "--in-car") {
      inCar = args[++i];
      if (!storeName) storeName = "web_state";
    } else if (a === "--out-car") {
      outCar = args[++i];
      if (!storeName) storeName = "web_state";
    } else if (a === "--store-name") {
      storeName = args[++i];
    } else if (a === "--ppm") {
      ppmOut = args[++i];
    } else if (a === "--tui") {
      showTui = true;
    } else if (a === "--fuel") {
      plan.limits.fuelLimit = BigInt(args[++i]);
    } else if (a === "--mem-pages") {
      plan.limits.maxMemoryPages = Number(args[++i]);
    } else if (a === "--pubkey") {
      pubkey = args[++i];
    } else {
      plan.args.push(a);
    }
  }

  let store = null;
  if (storeName) {
    plan.storeName = storeName;
    store = new MemBlockStore();
    if (inCar) {
      const carBytes = new Uint8Array(fs.readFileSync(inCar));
      importCheckpointCar(store, carBytes, storeName);
    }
  }

  const fsBackend = new NodeDirFsBackend(nodeMounts);
  const outcome = await executeMappPackage(mappBytes, {
    expectedPubkey: pubkey,
    plan,
    fsBackend,
    store,
  });

  if (outcome.consoleOutput.length > 0) {
    const txt = UTF8_DEC.decode(outcome.consoleOutput);
    for (const line of txt.split(/\r?\n/)) {
      if (line.length > 0) console.log(line);
    }
  }
  if (showTui && outcome.windows.length > 0) {
    process.stdout.write(outcome.windows[0].toTuiString());
  }
  if (ppmOut) {
    if (outcome.windows.length === 0) {
      console.error("mindvm-web run: --ppm requested, but guest opened no UI window");
      return 1;
    }
    const ppm = outcome.windows[0].toPpm();
    fs.writeFileSync(ppmOut, ppm);
    const digest = hexFromBytes(sha256(ppm));
    console.log(`MINDVM-WEB PPM=${ppmOut} ${outcome.windows[0].width}x${outcome.windows[0].height} (${ppm.length} BYTES) SHA256=${digest}`);
  }
  if (outCar && store && outcome.committedEpoch !== null) {
    const carBytes = exportCheckpointCar(store, storeName);
    fs.writeFileSync(outCar, carBytes);
    console.log(`MINDVM-WEB CAR=${outCar} BYTES=${carBytes.length} EPOCH=${outcome.committedEpoch}`);
  }

  const epTxt = outcome.committedEpoch !== null ? String(outcome.committedEpoch) : "NONE";
  console.log(`MINDVM EXIT=${outcome.exitCode} STEPS=${outcome.stepsExecuted} FUEL=${outcome.fuelUsed} PAGES=${outcome.memoryPages} EPOCH=${epTxt}`);
  return 0;
}

// ============================================================================
// Self-contained Wasm + .mapp v1 builder for `mindvm-web check` (MV-N01..N12 + qNaN)
// ============================================================================

function pushLebU32(out, val) {
  let v = val >>> 0;
  do { let b = v & 0x7f; v >>>= 7; if (v !== 0) b |= 0x80; out.push(b); } while (v !== 0);
}
function pushLebI32(out, val) {
  let v = val | 0, more = true;
  while (more) {
    let b = v & 0x7f; v >>= 7;
    if ((v === 0 && (b & 0x40) === 0) || (v === -1 && (b & 0x40) !== 0)) more = false; else b |= 0x80;
    out.push(b);
  }
}
function pushLebI64(out, valBig) {
  let v = BigInt.asIntN(64, valBig), more = true;
  while (more) {
    let b = Number(v & 0x7fn); v >>= 7n;
    if ((v === 0n && (b & 0x40) === 0) || (v === -1n && (b & 0x40) !== 0)) more = false; else b |= 0x80;
    out.push(b);
  }
}
function writeSec(out, id, p) { out.push(id); pushLebU32(out, p.length); for (const b of p) out.push(b); }
function writeStr(out, s) { const b = UTF8_ENC.encode(s); pushLebU32(out, b.length); for (const x of b) out.push(x); }

function buildTestMapp({
  appId = "web_test",
  abiMinor = 1,
  imports = [], // [{ mod, name, params, results }]
  funcs = [],   // [{ exportName, params, results, locals, body }]
  minPages = 1,
  maxPages = 4,
  manifestMaxPages = 4,
  fuelLimit = 10000n,
  dataSegs = [], // [{ offset, bytes }]
}) {
  const types = [];
  const intern = (params, results) => {
    const i = types.findIndex((t) =>
      t.params.length === params.length && t.results.length === results.length &&
      t.params.every((v, k) => v === params[k]) && t.results.every((v, k) => v === results[k])
    );
    if (i >= 0) return i;
    types.push({ params, results });
    return types.length - 1;
  };
  const impIndices = imports.map((im) => ({ ...im, tidx: intern(im.params, im.results) }));
  const fnDefs = funcs.map((fn) => ({ ...fn, tidx: intern(fn.params, fn.results) }));

  const w = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
  {
    const s = []; pushLebU32(s, types.length);
    for (const t of types) {
      s.push(0x60); pushLebU32(s, t.params.length); for (const p of t.params) s.push(p);
      pushLebU32(s, t.results.length); for (const r of t.results) s.push(r);
    }
    writeSec(w, 1, s);
  }
  if (impIndices.length > 0) {
    const s = []; pushLebU32(s, impIndices.length);
    for (const im of impIndices) { writeStr(s, im.mod); writeStr(s, im.name); s.push(0x00); pushLebU32(s, im.tidx); }
    writeSec(w, 2, s);
  }
  {
    const s = []; pushLebU32(s, fnDefs.length);
    for (const fn of fnDefs) pushLebU32(s, fn.tidx);
    writeSec(w, 3, s);
  }
  {
    const s = [0x01, 0x01]; pushLebU32(s, minPages); pushLebU32(s, maxPages);
    writeSec(w, 5, s);
  }
  {
    const exps = [{ name: "memory", kind: 0x02, idx: 0 }];
    fnDefs.forEach((fn, idx) => {
      if (fn.exportName) exps.push({ name: fn.exportName, kind: 0x00, idx: impIndices.length + idx });
    });
    const s = []; pushLebU32(s, exps.length);
    for (const e of exps) { writeStr(s, e.name); s.push(e.kind); pushLebU32(s, e.idx); }
    writeSec(w, 7, s);
  }
  {
    const s = []; pushLebU32(s, fnDefs.length);
    for (const fn of fnDefs) {
      const fb = [];
      pushLebU32(fb, fn.locals.length);
      for (const lvt of fn.locals) { pushLebU32(fb, 1); fb.push(lvt); }
      for (const b of fn.body) fb.push(b);
      fb.push(0x0b);
      pushLebU32(s, fb.length);
      for (const b of fb) s.push(b);
    }
    writeSec(w, 10, s);
  }
  if (dataSegs.length > 0) {
    const s = []; pushLebU32(s, dataSegs.length);
    for (const d of dataSegs) {
      s.push(0x00, 0x41); pushLebI32(s, d.offset); s.push(0x0b);
      pushLebU32(s, d.bytes.length);
      for (const b of d.bytes) s.push(b);
    }
    writeSec(w, 11, s);
  }

  const baseHash = hexFromBytes(sha256(new Uint8Array(w)));
  const codeId = `mapp1:${baseHash}`;
  // Custom section `"mind.component"`
  {
    const cs = [];
    writeStr(cs, "mind.component");
    for (const b of UTF8_ENC.encode("mind.wasm.component\0")) cs.push(b);
    cs.push(1, 0, abiMinor & 0xff, 0, 0, 0, 2, 0); // abi 1.<minor>, idl 0.2
    const cidB = UTF8_ENC.encode(codeId);
    const putU32 = (v) => cs.push(v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff);
    putU32(cidB.length); for (const b of cidB) cs.push(b);
    putU32(0); // 0 needs
    putU32(0); // 0 exports meta
    writeSec(w, 0, cs);
  }

  const wasmBytes = new Uint8Array(w);
  const out = [];
  const put = (arr) => { for (const b of arr) out.push(b); };
  const putU32 = (v) => out.push(v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff);
  const putU64 = (vBig) => { let v = BigInt(vBig); for (let i = 0; i < 8; i++) { out.push(Number(v & 0xffn)); v >>= 8n; } };
  const putMappBytes = (b) => { putU32(b.length); put(b); };
  const putMappStr = (s) => putMappBytes(UTF8_ENC.encode(s));
  const putFramed = (tag, payload) => { out.push(tag); putU32(payload.length); put(payload); };

  // 17-byte .mapp header
  put(UTF8_ENC.encode("MIND-APP\0"));
  out.push(1, 0, 0, 0); // 1.0
  putU32(4);

  // 0x01 Manifest
  const s1 = [];
  const s1Str = (s) => { const b = UTF8_ENC.encode(s); s1.push(b.length & 0xff, (b.length >>> 8) & 0xff, (b.length >>> 16) & 0xff, (b.length >>> 24) & 0xff, ...b); };
  s1Str(appId); s1Str(appId); s1Str("1.0.0"); s1Str("main"); s1Str("mind_main"); s1Str(codeId);
  s1.push(0); // no state schema
  s1.push(manifestMaxPages & 0xff, (manifestMaxPages >>> 8) & 0xff, 0, 0);
  let fl = BigInt(fuelLimit); for (let i = 0; i < 8; i++) { s1.push(Number(fl & 0xffn)); fl >>= 8n; }
  s1.push(0, 0, 0, 0); // 0 needs
  putFramed(0x01, s1);

  // 0x02 Components
  const s2 = [1, 0, 0, 0, 4, 0, 0, 0, ...UTF8_ENC.encode("main")];
  s2.push(wasmBytes.length & 0xff, (wasmBytes.length >>> 8) & 0xff, (wasmBytes.length >>> 16) & 0xff, (wasmBytes.length >>> 24) & 0xff, ...wasmBytes);
  putFramed(0x02, s2);

  // 0x03 Assets (0)
  putFramed(0x03, [0, 0, 0, 0]);

  const cid = sha256(new Uint8Array([...UTF8_ENC.encode("MIND-APP-CID-v1\0"), ...out]));
  const bk = UTF8_ENC.encode("mindvm-web-check/1.0");
  const s4 = [...cid, bk.length, 0, 0, 0, ...bk, 0];
  putFramed(0x04, s4);

  return new Uint8Array(out);
}

async function cmdCheck() {
  const assertRefused = async (id, fn, expectKind, expectCode, substr = null) => {
    try {
      await fn();
      throw new Error(`${id} did NOT fail as expected`);
    } catch (e) {
      if (!(e instanceof MindVmError) || e.kind !== expectKind || e.code !== expectCode) {
        throw new Error(`${id} expected ${expectKind}::${expectCode}, got ${e.kind}::${e.code} (${e.message})`);
      }
      if (substr && !e.message.includes(substr)) {
        throw new Error(`${id} missing '${substr}' in '${e.message}'`);
      }
      console.log(`[PASS] ${id}: ${e.message}`);
    }
  };

  const basePlan = () => {
    const p = defaultLaunchPlan();
    p.allowUi = true;
    p.mounts = [{ alias: "ro_docs", mode: "ReadOnly" }];
    return p;
  };

  // MV-N01: Prohibited WASI import
  await assertRefused("MV-N01", async () => {
    const m = buildTestMapp({
      imports: [{ mod: "wasi_snapshot_preview1", name: "fd_write", params: [0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] }],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x41, 0x00] }],
    });
    await executeMappPackage(m, { plan: basePlan() });
  }, "VmError", "ProhibitedWasiImport");

  // MV-N02: Unknown host import
  await assertRefused("MV-N02", async () => {
    const m = buildTestMapp({
      imports: [{ mod: "env", name: "system", params: [0x7f], results: [0x7f] }],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x41, 0x00] }],
    });
    await executeMappPackage(m, { plan: basePlan() });
  }, "VmError", "UnknownImport");

  // MV-N03: MC-12.4 explicit .mapp version refusal
  await assertRefused("MV-N03", async () => {
    const m = buildTestMapp({
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x41, 0x00] }],
    });
    m[9] = 2; m[10] = 0;
    parseAndVerifyMapp(m);
  }, "MappError", "UnsupportedVersion", "MC-12.4");

  // MV-N04: Tampered ArtifactCID
  await assertRefused("MV-N04", async () => {
    const m = buildTestMapp({
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x41, 0x00] }],
    });
    m[30] ^= 0x01;
    parseAndVerifyMapp(m);
  }, "MappError", "ArtifactCidMismatch");

  // MV-N05: Forged capability handle
  await assertRefused("MV-N05", async () => {
    const body = [0x42]; pushLebI64(body, HostCapTable.packHandle(0x77, 1));
    body.push(0x41, 0x00, 0x41, 0x00, 0x10, 0x00);
    const m = buildTestMapp({
      imports: [{ mod: "mind:console@1.0", name: "log", params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body }],
    });
    await executeMappPackage(m, { plan: basePlan() });
  }, "VmTrap", "ForgedHandle");

  const i32c = (v) => { const a = [0x41]; pushLebI32(a, v); return a; };

  // MV-N06: Capability handle KindMismatch (`UiWindow` passed to `mind:fs@1.0::read_file`)
  await assertRefused("MV-N06", async () => {
    const body = [
      0x20, 0x00, ...i32c(32), ...i32c(3), ...i32c(32), ...i32c(32), 0x10, 0x00, // open_window -> i64
      ...i32c(32), ...i32c(3), ...i32c(64), ...i32c(8), 0x10, 0x01,              // read_file with window handle!
    ];
    const m = buildTestMapp({
      imports: [
        { mod: "mind:ui@1.0", name: "open_window", params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7e] },
        { mod: "mind:fs@1.0", name: "read_file", params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] },
      ],
      dataSegs: [{ offset: 32, bytes: UTF8_ENC.encode("win") }],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body }],
    });
    await executeMappPackage(m, { plan: basePlan(), fsBackend: new MemFsBackend(1) });
  }, "VmTrap", "KindMismatch");

  // MV-N07: Stale / ABA generation handle after `cap_close` + slot reuse
  await assertRefused("MV-N07", async () => {
    const body = [
      0x20, 0x00, ...i32c(32), ...i32c(7), ...i32c(0), 0x10, 0x00, 0x22, 0x01, 0x10, 0x01, 0x1a, // open h1, close h1
      0x20, 0x00, ...i32c(32), ...i32c(7), ...i32c(0), 0x10, 0x00, 0x1a,                         // open h2 (gen+1)
      0x20, 0x01, ...i32c(48), ...i32c(5), ...i32c(64), ...i32c(8), 0x10, 0x02,                  // read with stale h1!
    ];
    const m = buildTestMapp({
      imports: [
        { mod: "mind:fs@1.0", name: "scope_open", params: [0x7e, 0x7f, 0x7f, 0x7f], results: [0x7e] },
        { mod: "mind:app@1.0", name: "cap_close", params: [0x7e], results: [0x7f] },
        { mod: "mind:fs@1.0", name: "read_file", params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] },
      ],
      dataSegs: [
        { offset: 32, bytes: UTF8_ENC.encode("ro_docs") },
        { offset: 48, bytes: UTF8_ENC.encode("a.txt") },
      ],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [0x7e], body }],
    });
    await executeMappPackage(m, { plan: basePlan(), fsBackend: new MemFsBackend(1) });
  }, "VmTrap", "StaleGeneration");

  // MV-N08: Revoked capability handle
  await assertRefused("MV-N08", async () => {
    const m = buildTestMapp({
      imports: [{ mod: "mind:console@1.0", name: "log", params: [0x7e, 0x7f, 0x7f], results: [0x7f] }],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x20, 0x00, 0x41, 0, 0x41, 0, 0x10, 0x00] }],
    });
    await executeMappPackage(m, { plan: basePlan(), revokeRootBeforeCall: true });
  }, "VmTrap", "RevokedCapability");

  // MV-N09: Deterministic OutOfFuel on infinite loop
  await assertRefused("MV-N09", async () => {
    const m = buildTestMapp({
      fuelLimit: 250n,
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00] }],
    });
    await executeMappPackage(m, { plan: basePlan() });
  }, "VmTrap", "OutOfFuel");

  // MV-N10: OutOfMemory exceeding 2-page ceiling on `memory.grow`
  await assertRefused("MV-N10", async () => {
    const p = basePlan();
    p.limits.maxMemoryPages = 2;
    const m = buildTestMapp({
      minPages: 1,
      maxPages: 8,
      manifestMaxPages: 8,
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x41, 0x04, 0x40, 0x00] }],
    });
    await executeMappPackage(m, { plan: p });
  }, "VmTrap", "OutOfMemory");

  // MV-N11: StackOverflow on unbounded recursion at `maxCallDepth = 32`
  await assertRefused("MV-N11", async () => {
    const p = basePlan();
    p.limits.maxCallDepth = 32;
    const m = buildTestMapp({
      fuelLimit: 100000n,
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body: [0x20, 0x00, 0x10, 0x00] }],
    });
    await executeMappPackage(m, { plan: p });
  }, "VmTrap", "StackOverflow");

  // MV-N12: Directory traversal (`../`, `/abs`) & `:ro` write refusal
  {
    const body = [
      0x20, 0x00, ...i32c(32), ...i32c(7), ...i32c(0), 0x10, 0x00, 0x21, 0x01, // scope = open("ro_docs", 0)
      0x20, 0x01, ...i32c(48), ...i32c(8), ...i32c(128), ...i32c(8), 0x10, 0x01, // read("../x.txt") == -5
      0x20, 0x01, ...i32c(64), ...i32c(5), ...i32c(32), ...i32c(4), 0x10, 0x02,  // write("a.txt") on :ro == -4
      0x6a, // (-5) + (-4) = -9
    ];
    const m = buildTestMapp({
      imports: [
        { mod: "mind:fs@1.0", name: "scope_open", params: [0x7e, 0x7f, 0x7f, 0x7f], results: [0x7e] },
        { mod: "mind:fs@1.0", name: "read_file", params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] },
        { mod: "mind:fs@1.0", name: "write_file", params: [0x7e, 0x7f, 0x7f, 0x7f, 0x7f], results: [0x7f] },
      ],
      dataSegs: [
        { offset: 32, bytes: UTF8_ENC.encode("ro_docs") },
        { offset: 48, bytes: UTF8_ENC.encode("../x.txt") },
        { offset: 64, bytes: UTF8_ENC.encode("a.txt") },
      ],
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [0x7e], body }],
    });
    const out = await executeMappPackage(m, { plan: basePlan(), fsBackend: new MemFsBackend(1) });
    if (out.exitCode !== ERR_PATH_TRAVERSAL + ERR_READ_ONLY || out.auditRefusals < 2) {
      throw new Error(`MV-N12 unexpected exit=${out.exitCode} refusals=${out.auditRefusals}`);
    }
    console.log(`[PASS] MV-N12: refused \`../x.txt\` (${ERR_PATH_TRAVERSAL}) and \`:ro\` write (${ERR_READ_ONLY})`);
  }

  // Canonical quiet-NaN check (`0x7fc00000` & `0x7ff8000000000000`) inside WebAssembly.instantiate!
  {
    // Negative signaling NaNs `0xff800001` (f32) and `0xfff00000deadbeef` (f64) + 0.0 -> canonical qNaNs!
    const body = [
      // f32: (0xff800001 + 0.0) reinterpreted as i32 == 0x7fc00000
      0x43, 0x01, 0x00, 0x80, 0xff,
      0x43, 0x00, 0x00, 0x00, 0x00,
      0x92, 0xbc,
      0x41, ...(() => { const a = []; pushLebI32(a, CANON_F32_NAN); return a; })(),
      0x47, // i32.ne
      0x04, 0x40, 0x41, 0x7f, 0x0f, 0x0b,
      // f64: (0xfff00000deadbeef + 0.0) reinterpreted as i64 == 0x7ff8000000000000
      0x44, 0xef, 0xbe, 0xad, 0xde, 0x00, 0x00, 0xf0, 0xff,
      0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
      0xa0, 0xbd,
      0x42, ...(() => { const a = []; pushLebI64(a, CANON_F64_NAN); return a; })(),
      0x52, // i64.ne
      0x04, 0x40, 0x41, 0x7e, 0x0f, 0x0b,
      0x41, 42,
    ];
    const m = buildTestMapp({
      funcs: [{ exportName: "mind_main", params: [0x7e], results: [0x7f], locals: [], body }],
    });
    const out = await executeMappPackage(m, { plan: basePlan() });
    if (out.exitCode !== 42) {
      throw new Error(`canonical qNaN failed: exitCode=${out.exitCode}`);
    }
    console.log("[PASS] APP-FP-QNAN: canonical quiet-NaN 0x7fc00000 (f32) and 0x7ff8000000000000 (f64) verified");
  }

  console.log("MINDVM-WEB CHECK: ALL 12 NEGATIVE VECTORS + CANONICAL QNAN PASSED");
  return 0;
}

async function main() {
  const args = process.argv.slice(2);
  if (args.length === 0 || args[0] === "--help" || args[0] === "-h") {
    console.log("mindvm-web 1.0 — standalone browser & Node.js .mapp v1 WebAssembly runner (RFC 002 §5.2)");
    console.log("Usage: node cli.mjs <info|verify|run|check> ...");
    process.exit(0);
  }
  try {
    let rc = 0;
    if (args[0] === "info") rc = cmdInfo(args.slice(1));
    else if (args[0] === "verify") rc = cmdVerify(args.slice(1));
    else if (args[0] === "run") rc = await cmdRun(args.slice(1));
    else if (args[0] === "check") rc = await cmdCheck();
    else {
      console.error(`mindvm-web: unknown subcommand \`${args[0]}\``);
      rc = 2;
    }
    process.exit(rc);
  } catch (e) {
    console.error(`mindvm-web refused: ${e.message || String(e)}`);
    process.exit(1);
  }
}

main();
