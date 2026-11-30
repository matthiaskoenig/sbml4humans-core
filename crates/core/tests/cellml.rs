//! CellML conversion has the same source limits, diagnostics and export path on both hosts.
use sbml4humans_core::{SourceOptions, prepare, source};

const MODEL: &str = r#"<model xmlns="http://www.cellml.org/cellml/2.0#" name="decay">
<units name="per_second"><unit units="second" exponent="-1"/></units><component name="main">
<variable name="t" units="second"/><variable name="x" units="dimensionless" initial_value="1"/><variable name="k" units="per_second" initial_value="0.1"/>
<math xmlns="http://www.w3.org/1998/Math/MathML"><apply><eq/><apply><diff/><bvar><ci>t</ci></bvar><ci>x</ci></apply><apply><minus/><apply><times/><ci>k</ci><ci>x</ci></apply></apply></apply></math>
</component></model>"#;

#[test]
fn every_cellml_version_has_linked_equations_and_conversion_provenance() {
    for version in ["1.0", "1.1", "2.0"] {
        let model = MODEL.replace("2.0#", &format!("{version}#"));
        let prepared = prepare(model.as_bytes(), &SourceOptions::default()).unwrap();
        let result = prepared.report(&SourceOptions::default()).unwrap();
        let info = &result.conversions["./model.xml"];
        assert_eq!(info.source_version, version);
        assert!(info.warnings.is_empty());
        assert!(
            result
                .manifest
                .entries
                .last()
                .unwrap()
                .format
                .ends_with("/cellml")
        );
        let report = &result.reports["./model.xml"].report;
        assert!(report.ode_error.is_none(), "{:?}", report.ode_error);
        assert_eq!(
            report.ode_system.as_ref().unwrap()["odes"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(String::from_utf8_lossy(&prepared.entries[0].xml).contains("<sbml"));
        assert_eq!(
            prepared.export("python", None, false, 10000).unwrap()["filename"],
            "decay.py"
        );
    }
}

#[test]
fn imports_are_refused_before_conversion_and_never_read() {
    for href in [
        "https://example.org/model.cellml",
        "file:///etc/passwd",
        "../../secret.cellml",
    ] {
        let model = format!(
            r#"<model xmlns="http://www.cellml.org/cellml/2.0#" xmlns:xlink="http://www.w3.org/1999/xlink" name="imports"><import xlink:href="{href}"><component name="x" component_ref="x"/></import></model>"#
        );
        let error = prepare(model.as_bytes(), &SourceOptions::default())
            .err()
            .unwrap();
        assert_eq!(error.kind, "refused");
        assert!(error.message.contains("Flatten the model"));
        assert!(!error.message.contains(href));
    }
}

#[test]
fn converter_warnings_remain_visible_and_converted_size_is_bounded() {
    let model = MODEL.replace(
        "<variable name=\"t\"",
        "<variable name=\"unset\" units=\"dimensionless\"/><variable name=\"t\"",
    );
    let report = source(model.as_bytes(), &SourceOptions::default()).unwrap();
    assert!(
        report.conversions["./model.xml"]
            .warnings
            .iter()
            .any(|w| w.contains("unset"))
    );
    let mut options = SourceOptions::default();
    options.limits.max_content_size = MODEL.len() + 1;
    assert_eq!(
        prepare(MODEL.as_bytes(), &options).err().unwrap().kind,
        "refused"
    );
}

#[test]
fn gzip_and_declared_archives_preserve_cellml_format_and_original_checksum() {
    use std::io::Write;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(MODEL.as_bytes()).unwrap();
    let bytes = gzip.finish().unwrap();
    let prepared = prepare(&bytes, &SourceOptions::default()).unwrap();
    assert_ne!(
        prepared.entries[0].checksum,
        prepare(MODEL.as_bytes(), &SourceOptions::default())
            .unwrap()
            .entries[0]
            .checksum
    );
    assert_eq!(
        prepared.entries[0]
            .conversion
            .as_ref()
            .unwrap()
            .source_format,
        "CellML"
    );
    let mut zip = pymetadata_core::zip::Writer::new(Vec::new());
    zip.add_stored("manifest.xml", br#"<omexManifest><content location="model.cellml" format="http://identifiers.org/combine.specifications/cellml" master="true"/></omexManifest>"#).unwrap();
    zip.add_stored("model.cellml", MODEL.as_bytes()).unwrap();
    let report = source(&zip.into_bytes().unwrap(), &SourceOptions::default()).unwrap();
    assert!(report.conversions.contains_key("./model.cellml"));
    assert_eq!(report.reports.len(), 1);
}
