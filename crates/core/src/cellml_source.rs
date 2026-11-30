//! CellML admission through the released, pure Rust sbml2cellml converter.
//! No import, filesystem or network resolver is installed in either host.
use crate::ReportError;
use serde::Serialize;
use std::borrow::Cow;

/// Provenance and diagnostics of the SBML model derived from one CellML input.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConversion {
    /// Original model format.
    pub source_format: &'static str,
    /// Original CellML version.
    pub source_version: &'static str,
    /// Converter and immutable release used by both hosts.
    pub converter: &'static str,
    /// Diagnostics from the converter, including any omitted source mathematics.
    pub warnings: Vec<String>,
}

/// Adapt a standalone CellML model without changing already-SBML source bytes.
pub(crate) fn adapt(
    source: &[u8],
) -> Result<(Cow<'_, [u8]>, Option<ModelConversion>), ReportError> {
    let Ok(text) = std::str::from_utf8(source) else {
        // The SBML reader also supports non-UTF-8 XML encodings.
        return Ok((Cow::Borrowed(source), None));
    };
    if !text.contains("http://www.cellml.org/cellml/") {
        return Ok((Cow::Borrowed(source), None));
    }
    let xml = roxmltree::Document::parse(text).map_err(malformed)?;
    let root = xml.root_element();
    if root.tag_name().name() != "model"
        || cellml::Version::from_namespace(root.tag_name().namespace().unwrap_or("")).is_none()
    {
        return Ok((Cow::Borrowed(source), None));
    }
    let input = cellml::read(text).map_err(malformed)?;
    if !input.model.imports.is_empty() {
        return Err(ReportError::refused(
            "CellML imports are not resolved. Flatten the model with sbml2cellml before opening it. No external files were read.",
        ));
    }
    let converted = convert::convert(&input.model).map_err(malformed)?;
    let provenance = ModelConversion {
        source_format: "CellML",
        source_version: match input.version {
            cellml::Version::V1_0 => "1.0",
            cellml::Version::V1_1 => "1.1",
            cellml::Version::V2_0 => "2.0",
        },
        converter: "sbml2cellml 0.6.0",
        warnings: converted.warnings,
    };
    Ok((
        Cow::Owned(converted.document.to_xml().into_bytes()),
        Some(provenance),
    ))
}

fn malformed(error: impl std::fmt::Display) -> ReportError {
    ReportError {
        kind: "malformed",
        message: format!("CellML conversion failed: {error}"),
    }
}
