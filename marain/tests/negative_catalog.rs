// Automated 1-to-1 verification of every negative example in `marain/examples/negative/` against `marain/spec/negative-examples.md`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use marain::compile_source;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

const EXPECTED_NEGATIVES: &[(&str, &str)] = &[
    ("n01_undeclared_effect.mrn", "UNDECLARED_EFFECT"),
    ("n02_effect_hidden_in_var.mrn", "UNDECLARED_EFFECT"),
    ("n03_use_after_move.mrn", "USE_AFTER_MOVE"),
    ("n04_missing_move_annotation.mrn", "MISSING_MOVE_ANNOTATION"),
    ("n05_inconsistent_branch_move.mrn", "INCONSISTENT_BRANCH_CONSUMPTION"),
    ("n06_cap_hidden_in_val.mrn", "HIDDEN_AUTHORITY_IN_VAL"),
    ("n07_escaping_borrow.mrn", "ESCAPING_BORROW"),
    ("n08_borrow_across_perform.mrn", "BORROW_ACROSS_SUSPENSION"),
    ("n09_double_resume.mrn", "DOUBLE_RESUME"),
    ("n10_share_rw_forbidden.mrn", "SHARE_RW_PROHIBITED"),
    ("n11_unconsumed_linear_endpoint.mrn", "UNCONSUMED_LINEAR"),
    ("n12_forged_cap_from_u64.mrn", "TYPE_MISMATCH"),
    ("n13_ipc_cap_forbidden_by_contract.mrn", "CAP_FORBIDDEN_BY_CONTRACT"),
    ("n14_non_exhaustive_match.mrn", "NON_EXHAUSTIVE_MATCH"),
];

#[test]
fn negative_examples_bijection_with_spec_and_exact_refusal_codes() {
    let root = crate_root();
    let spec_doc = fs::read_to_string(root.join("spec/negative-examples.md")).expect("read negative-examples.md");
    let neg_dir = root.join("examples/negative");

    let mut files_on_disk = BTreeSet::new();
    for entry in fs::read_dir(&neg_dir).expect("read examples/negative") {
        let entry = entry.unwrap();
        let fname = entry.file_name().to_string_lossy().to_string();
        if fname.ends_with(".mrn") {
            files_on_disk.insert(fname);
        }
    }

    let expected_files: BTreeSet<String> = EXPECTED_NEGATIVES.iter().map(|(f, _)| (*f).to_string()).collect();
    assert_eq!(
        files_on_disk, expected_files,
        "every negative example file in examples/negative/ must be registered 1-to-1"
    );

    for &(file_name, expected_code) in EXPECTED_NEGATIVES {
        assert!(
            spec_doc.contains(file_name),
            "spec/negative-examples.md must document `{}`",
            file_name
        );
        let path = neg_dir.join(file_name);
        let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed reading {file_name}: {e}"));
        match compile_source(&src) {
            Ok(_) => panic!("negative example `{file_name}` unexpectedly compiled without error!"),
            Err(diag) => {
                assert_eq!(
                    diag.code, expected_code,
                    "negative example `{}` failed with `{}` ({}), expected `{}`",
                    file_name, diag.code, diag.message, expected_code
                );
                let rendered = diag.render(file_name, &src);
                assert!(rendered.contains(expected_code));
            }
        }
    }
}
