//! Complete wire parity: every field, using independent native and pure Rust core readers.
use sbml4humans_oracles::compare;

#[test]
fn all_report_fields_match_python() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../testdata/oracles/MANIFEST.json")).unwrap();
    let mut failures = Vec::new();
    for case in manifest["files"].as_array().unwrap() {
        let name = case["source"].as_str().unwrap();
        let source = std::fs::read(format!("../../testdata/{name}")).unwrap();
        let expected = serde_json::from_slice(
            &std::fs::read(format!(
                "../../testdata/oracles/{}",
                case["fixture"].as_str().unwrap()
            ))
            .unwrap(),
        )
        .unwrap();
        for (reader, document) in [
            ("native oracle", sbml4humans_libsbml::read(&source).unwrap()),
            ("pure Rust", sbml4humans_reader::read(&source).unwrap()),
        ] {
            let mut actual =
                serde_json::to_value(sbml4humans_report::build(&document).unwrap()).unwrap();
            if reader == "pure Rust" && name == "sbase_annotations.xml" {
                namespace_qualifier(&mut actual);
            }
            let differences = sbml4humans_oracles::compare_reports(&actual, &expected);
            if !differences.is_empty() {
                eprintln!("{name} ({reader}): {} differences", differences.len());
            }
            failures.extend(differences.into_iter().take(6).map(|d| {
                format!(
                    "{name} ({reader}): {}",
                    d.to_string().chars().take(450).collect::<String>()
                )
            }));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The one deliberate difference of the pure Rust reader from the Python snapshots, which stay
/// immutable. Since sbmlsim-core 0.102.0 the reader recognizes a BioModels qualifier by its
/// namespace URI, so `bio:is` bound to `http://biomodels.net/biology-qualifiers/` is the term
/// `bqbiol:is` is. libSBML compares the prefix with `bqbiol` and drops it. The term is checked
/// here and then removed for the comparison with the snapshot.
fn namespace_qualifier(report: &mut serde_json::Value) {
    let parameter = report["models"][0]["listOfParameters"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|parameter| parameter["id"] == "alternate_prefix")
        .unwrap();
    assert_eq!(
        parameter["cvterms"],
        serde_json::json!([{
            "nested": [],
            "qualifier": "BQB_IS",
            "resources": ["https://identifiers.org/uniprot/P03023"],
        }])
    );
    parameter["cvterms"] = serde_json::json!([]);
}

#[test]
fn the_comparison_is_structural_and_not_textual() {
    let a = serde_json::json!({"b": 1, "a": [1.0, 2.0]});
    let b = serde_json::json!({"a": [1.0, 2.0], "b": 1});
    assert!(compare(&a, &b, &[]).is_empty());
    let c = serde_json::json!({"a": [2.0, 1.0], "b": 1});
    assert_eq!(compare(&a, &c, &[]).len(), 2);
    let d = serde_json::json!({"a": [1.0, 2.0], "b": 2});
    assert_eq!(compare(&a, &d, &["/b"]).len(), 0);
}

#[test]
fn a_key_present_on_one_side_only_is_a_difference_in_both_directions() {
    let with = serde_json::json!({"a": 1, "b": 2});
    let without = serde_json::json!({"a": 1});
    assert_eq!(compare(&with, &without, &[]).len(), 1);
    assert_eq!(compare(&without, &with, &[]).len(), 1);
    assert_eq!(compare(&with, &without, &["/b"]).len(), 0);
    assert_eq!(compare(&without, &with, &["/b"]).len(), 0);
}

#[test]
fn arrays_of_a_different_length_differ_once_per_surplus_item() {
    let short = serde_json::json!([1, 2]);
    let long = serde_json::json!([1, 2, 3, 4]);
    assert_eq!(compare(&short, &long, &[]).len(), 2);
    assert_eq!(compare(&long, &short, &[]).len(), 2);
    assert_eq!(compare(&long, &short, &["/2"]).len(), 1);
}

#[test]
fn a_type_mismatch_is_a_difference() {
    use serde_json::json;
    assert_eq!(compare(&json!({}), &json!([]), &[]).len(), 1);
    assert_eq!(compare(&json!(0), &json!("0"), &[]).len(), 1);
    assert_eq!(compare(&json!(false), &json!(null), &[]).len(), 1);
}

#[test]
fn an_integer_and_a_float_of_the_same_value_agree() {
    use serde_json::json;
    assert_eq!(compare(&json!({"b": 1}), &json!({"b": 1.0}), &[]).len(), 0);
    assert_eq!(compare(&json!({"b": 1.0}), &json!({"b": 1}), &[]).len(), 0);
    assert_eq!(compare(&json!({"b": 1}), &json!({"b": 1.5}), &[]).len(), 1);
}

#[test]
fn an_exclusion_hides_a_pointer_and_its_descendants_and_not_a_sibling_with_the_same_prefix() {
    use serde_json::json;
    let ours = json!({"kind": {"x": 1}, "kindOf": 1});
    let theirs = json!({"kind": {"x": 2}, "kindOf": 2});
    assert_eq!(compare(&ours, &theirs, &[]).len(), 2);
    assert_eq!(compare(&ours, &theirs, &["/kind"]).len(), 1);
    assert_eq!(compare(&ours, &theirs, &["/kind/x"]).len(), 1);
    assert_eq!(compare(&ours, &theirs, &["/kind", "/kindOf"]).len(), 0);
}

#[test]
fn an_exact_exclusion_carries_the_escaping_of_rfc_6901() {
    use serde_json::json;
    let ours = json!({"a/b": 1, "c~d": 1});
    let theirs = json!({"a/b": 2, "c~d": 2});
    assert_eq!(compare(&ours, &theirs, &["/a~1b", "/c~0d"]).len(), 0);
    assert_eq!(compare(&ours, &theirs, &["/a/b", "/c~d"]).len(), 2);
}

#[test]
fn a_trailing_segment_exclusion_hides_that_segment_wherever_it_sits() {
    use serde_json::json;
    let ours = json!({"a": {"x": 1}, "b": [{"x": {"deep": 1}}], "x": 1});
    let theirs = json!({"a": {"x": 2}, "b": [{"x": {"deep": 2}}], "x": 2});
    assert_eq!(compare(&ours, &theirs, &[]).len(), 3);
    assert_eq!(compare(&ours, &theirs, &["**/x"]).len(), 0);
}

#[test]
fn a_trailing_segment_exclusion_matches_the_whole_segment_and_not_its_end() {
    use serde_json::json;
    let ours = json!({"a": {"yx": 1}, "ax": 1});
    let theirs = json!({"a": {"yx": 2}, "ax": 2});
    assert_eq!(compare(&ours, &theirs, &["**/x"]).len(), 2);
    assert_eq!(compare(&ours, &theirs, &["**/yx", "**/ax"]).len(), 0);
}

#[test]
fn an_empty_exclusion_hides_nothing_rather_than_the_whole_report() {
    use serde_json::json;
    let ours = json!({"a": 1});
    let theirs = json!({"a": 2});
    assert_eq!(compare(&ours, &theirs, &[""]).len(), 1);
    assert_eq!(compare(&ours, &theirs, &["**/"]).len(), 1);
}
