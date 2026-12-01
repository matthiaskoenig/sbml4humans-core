//! Selected definitions retain their own equations and exports within the admitted composition.
use sbml4humans_core::{SourceOptions, prepare};

#[test]
fn scoped_math_links_authored_definition_and_keeps_parent_composition() {
    let source = prepare(
        include_bytes!("standard_comp.xml"),
        &SourceOptions::default(),
    )
    .unwrap();
    let export = source
        .export_model(
            "math",
            None,
            false,
            10000,
            Some("standard_decay/Model:standard_decay"),
        )
        .unwrap();
    let math: serde_json::Value =
        serde_json::from_str(export["content"].as_str().unwrap()).unwrap();
    assert_eq!(math["modelPk"], "standard_decay/Model:standard_decay");
    assert!(math["odeError"].is_null());
    assert_eq!(math["odeSystem"]["odes"].as_array().unwrap().len(), 1);
    assert_eq!(
        math["odeSystem"]["odes"][0]["variable"],
        "standard_decay/Parameter:x"
    );
    let initial = math["odeSystem"]["initial"].as_array().unwrap();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0]["variable"], "standard_decay/Parameter:x");
    assert_eq!(initial[0]["origin"], "initial_value");
    assert_eq!(initial[0]["lines"], serde_json::json!(["2"]));

    let parent = source.report(&SourceOptions::default()).unwrap();
    let system = parent.reports["./model.xml"]
        .report
        .ode_system
        .as_ref()
        .unwrap();
    assert_eq!(system["odes"].as_array().unwrap().len(), 3);
    let initial = system["initial"].as_array().unwrap();
    assert_eq!(initial.len(), 3);
    let root = initial
        .iter()
        .find(|row| row["variable"] == "parent/Parameter:p")
        .unwrap();
    assert_eq!(root["lines"], serde_json::json!(["99"]));
    let instances: Vec<_> = initial
        .iter()
        .filter(|row| row["variable"].is_null())
        .collect();
    assert_eq!(instances.len(), 2);
    assert!(
        instances
            .iter()
            .all(|row| row["lines"] == serde_json::json!(["2"]))
    );
    assert_ne!(instances[0]["lhs"], instances[1]["lhs"]);
    for fmt in ["python", "markdown", "typst", "latex"] {
        let export = source
            .export_model(
                fmt,
                None,
                false,
                10000,
                Some("standard_decay/Model:standard_decay"),
            )
            .unwrap();
        assert!(!export["content"].as_str().unwrap().contains("clock_scale"));
        assert!(
            export["filename"]
                .as_str()
                .unwrap()
                .starts_with("standard_decay.")
        );
    }
}

#[test]
fn nested_definition_scope_and_unknown_keys_do_not_fall_back_to_parent() {
    let source = prepare(
        include_bytes!("standard_comp.xml"),
        &SourceOptions::default(),
    )
    .unwrap();
    let export = source
        .export_model(
            "math",
            None,
            false,
            10000,
            Some("standard_nested/Model:standard_nested"),
        )
        .unwrap();
    let math: serde_json::Value =
        serde_json::from_str(export["content"].as_str().unwrap()).unwrap();
    assert_eq!(math["odeSystem"]["odes"].as_array().unwrap().len(), 1);
    assert!(math["odeSystem"].to_string().contains("nested"));
    assert!(
        source
            .export_model("math", None, false, 10000, Some("missing/Model:missing"))
            .is_err()
    );
    assert!(
        source
            .export_model(
                "sbml-source",
                None,
                false,
                10000,
                Some("missing/Model:missing")
            )
            .is_err()
    );
}

#[test]
fn scoped_budget_and_missing_references_are_independent_of_the_parent() {
    let xml = std::str::from_utf8(include_bytes!("standard_comp.xml")).unwrap().replace(
        "</sbml>",
        r#"<comp:listOfExternalModelDefinitions><comp:externalModelDefinition comp:id="unrelated" comp:source="missing.xml"/></comp:listOfExternalModelDefinitions></sbml>"#,
    );
    let source = prepare(xml.as_bytes(), &SourceOptions::default()).unwrap();
    // The parent expands to more elements, but each selected definition has its own budget.
    let math = source
        .export_model(
            "math",
            None,
            false,
            10,
            Some("standard_decay/Model:standard_decay"),
        )
        .unwrap();
    let math: serde_json::Value = serde_json::from_str(math["content"].as_str().unwrap()).unwrap();
    assert!(math["odeError"].is_null(), "{math}");
    let nested = source
        .export_model(
            "math",
            None,
            false,
            10000,
            Some("standard_nested/Model:standard_nested"),
        )
        .unwrap();
    let nested: serde_json::Value =
        serde_json::from_str(nested["content"].as_str().unwrap()).unwrap();
    assert!(nested["odeError"].is_null(), "{nested}");
    let too_small = source
        .export_model(
            "math",
            None,
            false,
            1,
            Some("standard_decay/Model:standard_decay"),
        )
        .unwrap();
    let too_small: serde_json::Value =
        serde_json::from_str(too_small["content"].as_str().unwrap()).unwrap();
    assert!(too_small["odeSystem"].is_null());
    assert!(too_small["odeError"].as_str().unwrap().contains("budget"));
    let broken = xml.replace(
        "comp:modelRef=\"standard_decay\"",
        "comp:modelRef=\"unrelated\"",
    );
    let broken = prepare(broken.as_bytes(), &SourceOptions::default()).unwrap();
    let failed = broken
        .export_model(
            "math",
            None,
            false,
            10000,
            Some("standard_nested/Model:standard_nested"),
        )
        .unwrap();
    let failed: serde_json::Value =
        serde_json::from_str(failed["content"].as_str().unwrap()).unwrap();
    assert!(failed["odeSystem"].is_null());
    assert!(!failed["odeError"].as_str().unwrap().is_empty());
}
