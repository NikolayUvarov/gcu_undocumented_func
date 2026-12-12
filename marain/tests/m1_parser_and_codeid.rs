// M1 verification: lexer, parser, name resolution, static type/effect/ownership checker, canonical codec, and CodeID vectors.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use marain::check::{check_module_with_externals, FnSig};
use marain::codec::{decode_canonical, encode_canonical, CodecError, CODEC_VERSION, SEMANTICS_VERSION};
use marain::compile_source;
use marain::core_ir::{CoreEffectRow, CoreType};
use marain::parser::parse_module;
use marain::pretty::pretty_print_core;
use marain::resolve::resolve_module;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn code_id_invariant_under_whitespace_comments_and_alpha_renaming() {
    let dep_cid = "mrn1:1111111111111111111111111111111111111111111111111111111111111111";
    let mut ext = HashMap::new();
    ext.insert(
        (dep_cid.to_string(), "hash_tag".to_string()),
        FnSig {
            type_arity: 0,
            row_arity: 0,
            params: vec![CoreType::U64],
            effects: CoreEffectRow::pure(),
            ret: CoreType::U64,
        },
    );

    let src_a = format!(
        r#"
        // Leading header comment that must not affect CodeID.
        module demo.identity
        import StoreAlias = "{dep}"

        effect Log {{
            fn write(msg: String) -> Result<Unit, String>
        }}
        effect Audit {{
            fn mark(code: U64) -> Unit
        }}

        handler MuteAudit for Audit {{
            mark(_code, resume) => resume(())
        }}

        fn transform<T, U, effect e>(item: T, mapper: fn(T) -> {{Log | e}} U, seed: U64) -> {{Audit, Log | e}} U {{
            let tagged = StoreAlias.hash_tag(seed)
            perform Audit.mark(tagged)
            let out = mapper(item)
            out
        }}

        fn run_box(input: U64) -> {{Log}} Result<U64, String> {{
            let boxed = iso_new(input + 10)
            let peek = iso_read(borrow(boxed))
            let unwrapped = iso_into(move boxed)
            match perform Log.write("done") {{
                Ok(()) => Ok(handle ( {call} ) with MuteAudit),
                Err(reason) => Err(reason),
            }}
        }}
        "#,
        dep = dep_cid,
        call = "transform<U64, U64, {}>(unwrapped + peek, |x: U64| -> {Log} U64 { x * 2 }, 7)"
    );

    // Identical semantics with altered whitespace, extra comments, reordered `{Log, Audit | eff}` effect set,
    // renamed import alias (`StoreAlias` -> `S`), renamed generic params (`<T, U, effect e>` -> `<A, B, effect row>`),
    // renamed value params, `let` bindings, pattern variables, closure params, and handler `resume` binder!
    let src_b = format!(
        r#"
        module demo.identity;

        // Different alias name pointing to the exact same dependency CodeID:
        import S = "{dep}";

        effect Log {{ fn write(text: String) -> Result<Unit, String>; }}
        effect Audit {{ fn mark(num: U64) -> Unit; }}

        handler MuteAudit for Audit {{
            // Renamed operation arg and continuation binder (`k` instead of `resume`)
            mark(ignored_num, k) => k(()),
        }}

        fn transform<A, B, effect row>(
            val_in: A,
            f_cb: fn(A) -> {{Log | row}} B,
             n0: U64,
        ) -> {{Log, Audit | row}} B {{
            let h: U64 = S.hash_tag(n0);
            perform Audit.mark(h);
            let mapped_val: B = f_cb(val_in);
            mapped_val
        }}

        fn run_box(z: U64) -> {{Log}} Result<U64, String> {{
            // Extra comment inside function body
            let holder: iso<U64> = iso_new((z + 10));
            let snap: U64 = iso_read(borrow(holder));
            let plain: U64 = iso_into(move holder);
            match (perform Log.write("done")) {{
                Ok(()) => Ok<U64, String>((handle (transform<U64, U64, {{}}>((plain + snap), |n: U64| -> {{Log}} U64 {{ (n * 2) }}, 7)) with MuteAudit)),
                Err(err_msg) => Err<U64, String>(err_msg),
            }}
        }}
        "#,
        dep = dep_cid
    );

    let mut core_a = resolve_module(&parse_module(&src_a).expect("parse A")).expect("resolve A");
    check_module_with_externals(&mut core_a, &ext).expect("check A");

    let mut core_b = resolve_module(&parse_module(&src_b).expect("parse B")).expect("resolve B");
    check_module_with_externals(&mut core_b, &ext).expect("check B");

    assert_eq!(core_a.module_code_id, core_b.module_code_id);
    for (da, db) in core_a.decls.iter().zip(core_b.decls.iter()) {
        assert_eq!(da.code_id(), db.code_id(), "mismatch on {}", da.primary_name());
    }
    assert_eq!(encode_canonical(&core_a), encode_canonical(&core_b));
}

#[test]
fn code_id_changes_on_semantic_or_dependency_edits() {
    let dep1 = "mrn1:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let dep2 = "mrn1:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    let make_ext = |dep: &str| {
        let mut m = HashMap::new();
        m.insert(
            (dep.to_string(), "ext_fn".to_string()),
            FnSig {
                type_arity: 0,
                row_arity: 0,
                params: vec![CoreType::U64],
                effects: CoreEffectRow::pure(),
                ret: CoreType::U64,
            },
        );
        m
    };

    let compile_with_dep = |src: &str, dep: &str| -> marain::core_ir::CoreModule {
        let mut c = resolve_module(&parse_module(src).expect("parse")).expect("resolve");
        check_module_with_externals(&mut c, &make_ext(dep)).expect("check");
        c
    };

    let base_src = format!(
        r#"
        import Ext = "{dep1}"
        effect Log {{ fn write(msg: String) -> Unit }}
        effect Trace {{ fn ping() -> Unit }}
        handler NoopLog for Log {{ write(_m, resume) => resume(()) }}
        fn helper(x: U64) -> {{}} U64 {{ x + 1 }}
        fn entry(v: iso<U64>) -> {{Log}} U64 {{
            perform Log.write("alpha")
            let n = iso_into(move v)
            Ext.ext_fn(helper(n))
        }}
        "#
    );
    let base = compile_with_dep(&base_src, dep1);
    let base_entry_cid = base.decls.last().unwrap().code_id().to_string();

    // 1. Changed string literal ("alpha" -> "beta")
    let lit_changed = compile_with_dep(&base_src.replace("\"alpha\"", "\"beta\""), dep1);
    assert_ne!(base_entry_cid, lit_changed.decls.last().unwrap().code_id());

    // 2. Changed integer literal in transitive helper (`x + 1` -> `x + 2`) changes BOTH helper and caller `entry`!
    let helper_changed = compile_with_dep(&base_src.replace("x + 1", "x + 2"), dep1);
    assert_ne!(base_entry_cid, helper_changed.decls.last().unwrap().code_id());

    // 3. Changed operator (`x + 1` -> `x - 1`)
    let op_changed = compile_with_dep(&base_src.replace("x + 1", "x - 1"), dep1);
    assert_ne!(base_entry_cid, op_changed.decls.last().unwrap().code_id());

    // 4. Changed effect signature on `entry` (`{Log}` -> `{Log, Trace}`)
    let eff_changed = compile_with_dep(&base_src.replace("-> {Log} U64", "-> {Log, Trace} U64"), dep1);
    assert_ne!(base_entry_cid, eff_changed.decls.last().unwrap().code_id());

    // 5. Changed ownership wrapper (`v: iso<U64>` -> `v: val<U64>`)
    let val_src = base_src
        .replace("v: iso<U64>", "v: val<U64>")
        .replace("iso_into(move v)", "val_get(v)");
    let own_changed = compile_with_dep(&val_src, dep1);
    assert_ne!(base_entry_cid, own_changed.decls.last().unwrap().code_id());

    // 6. Changed dependency CodeID (`dep1` -> `dep2`)
    let dep_changed = compile_with_dep(&base_src.replace(dep1, dep2), dep2);
    assert_ne!(base_entry_cid, dep_changed.decls.last().unwrap().code_id());
    assert_ne!(base.module_code_id, dep_changed.module_code_id);
}

#[test]
fn canonical_codec_pretty_parse_roundtrip_preserves_bytes_and_code_id() {
    let sec12 = fs::read_to_string(crate_root().join("examples/rfc001_sec12.mrn")).expect("read sec12");
    let ipc = fs::read_to_string(crate_root().join("examples/ipc_audit_pipeline.mrn")).expect("read ipc");
    let poly_and_rec = r#"
        module roundtrip.full

        record Pair<A, B> {
            left: A,
            right: B,
        }

        enum MaybeVal<T> {
            Empty,
            Just(T),
        }

        effect Tick {
            fn step(n: U64) -> U64
        }

        rec {
            fn is_even(n: U64) -> {} Bool {
                if n == 0 {
                    true
                } else {
                    is_odd(n - 1)
                }
            }

            fn is_odd(n: U64) -> {} Bool {
                if n == 0 {
                    false
                } else {
                    is_even(n - 1)
                }
            }
        }

        fn apply_twice<T, effect e>(x: T, f: fn(T) -> {e} T) -> {e} T {
            let y = f(x)
            f(y)
        }

        fn check_all() -> {} U64 {
            let p = Pair<U64, Bool> { left: 6, right: is_even(6) }
            let m: MaybeVal<U64> = if p.right { MaybeVal.Just<U64>(p.left) } else { MaybeVal.Empty<U64>() }
            let v = match m {
                MaybeVal.Empty => 0,
                MaybeVal.Just(k) => k,
            }
            handle (apply_twice<U64, {Tick}>(v, |a: U64| -> {Tick} U64 { perform Tick.step(a) })) with Tick {
                return(final_v) => final_v + 1,
                step(cur, resume) => resume(cur + 10),
            }
        }
    "#;

    for (label, src) in [
        ("rfc001_sec12", sec12.as_str()),
        ("ipc_audit_pipeline", ipc.as_str()),
        ("poly_and_rec", poly_and_rec),
    ] {
        let core1 = compile_source(src).unwrap_or_else(|e| panic!("{label} initial compile failed: {e}"));
        let bytes1 = encode_canonical(&core1);
        let decoded = decode_canonical(&bytes1).unwrap_or_else(|e| panic!("{label} decode failed: {e}"));
        assert_eq!(core1, decoded, "{label}: decode_canonical must preserve CoreModule");

        let formatted = pretty_print_core(&decoded);
        let core2 = compile_source(&formatted)
            .unwrap_or_else(|e| panic!("{label} re-compile failed:\n{}\nFormatted:\n{}", e, formatted));
        let bytes2 = encode_canonical(&core2);

        assert_eq!(bytes1, bytes2, "{label}: canonical bytes must round-trip byte-for-byte");
        assert_eq!(core1.module_code_id, core2.module_code_id);
        for (d1, d2) in core1.decls.iter().zip(core2.decls.iter()) {
            assert_eq!(d1.code_id(), d2.code_id());
        }
    }
}

#[test]
fn canonical_codec_refuses_unsupported_versions_and_corruption() {
    let core = compile_source("fn id(x: U64) -> {} U64 { x }").expect("compile");
    let bytes = encode_canonical(&core);

    let mut bad_magic = bytes.clone();
    bad_magic[0] = b'X';
    assert_eq!(decode_canonical(&bad_magic), Err(CodecError::BadMagic));

    let mut bad_codec_ver = bytes.clone();
    bad_codec_ver[12..14].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(
        decode_canonical(&bad_codec_ver),
        Err(CodecError::UnsupportedVersion {
            codec_version: 2,
            semantics_version: SEMANTICS_VERSION,
        })
    );

    let mut bad_sem_ver = bytes.clone();
    bad_sem_ver[14..16].copy_from_slice(&99u16.to_le_bytes());
    assert_eq!(
        decode_canonical(&bad_sem_ver),
        Err(CodecError::UnsupportedVersion {
            codec_version: CODEC_VERSION,
            semantics_version: 99,
        })
    );

    let mut trailing = bytes.clone();
    trailing.push(0x00);
    assert_eq!(decode_canonical(&trailing), Err(CodecError::TrailingBytes(1)));
}

#[test]
fn mutual_recursion_rec_group_code_id_and_eval() {
    let order_ab = r#"
        rec {
            fn even(n: U64) -> {} Bool { if n == 0 { true } else { odd(n - 1) } }
            fn odd(n: U64) -> {} Bool { if n == 0 { false } else { even(n - 1) } }
        }
    "#;
    let order_ba = r#"
        rec {
            fn odd(n: U64) -> {} Bool { if n == 0 { false } else { even(n - 1) } }
            fn even(n: U64) -> {} Bool { if n == 0 { true } else { odd(n - 1) } }
        }
    "#;
    let c_ab = compile_source(order_ab).expect("compile ab");
    let c_ba = compile_source(order_ba).expect("compile ba");
    // RFC 001 §8.2: declaration order of a `rec` group is preserved and reordering members changes groupCID.
    assert_ne!(c_ab.decls[0].code_id(), c_ba.decls[0].code_id());
}
