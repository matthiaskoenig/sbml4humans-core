//! Isolated browser worker host of native-equivalent libSBML validation.
use sbml4humans_libsbml::{
    ElementPositions, ValidationContent, ValidationSession, ValidationSource,
};
use std::cell::RefCell;
use std::collections::HashSet;
#[derive(Default)]
struct State {
    input: Vec<u8>,
    output: Vec<u8>,
    session: Option<ValidationSession>,
    skipped: HashSet<String>,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }
fn publish(state: &mut State, result: Result<serde_json::Value, String>) -> i32 {
    let (status, value) = match result {
        Ok(value) => (0, value),
        Err(message) => (1, serde_json::json!({"message":message})),
    };
    state.output = serde_json::to_vec(&value).expect("JSON value");
    status
}
/// Allocate bounded input in the worker's heap.
#[unsafe(no_mangle)]
pub extern "C" fn validation_alloc(length: usize) -> *mut u8 {
    STATE.with(|cell| {
        let mut s = cell.borrow_mut();
        s.input.clear();
        if length > sbml4humans_core::MAX_INPUT_BYTES + 65536
            || s.input.try_reserve(length).is_err()
        {
            return std::ptr::null_mut();
        }
        s.input.resize(length, 0);
        s.input.as_mut_ptr()
    })
}
/// Prepare closed source documents and canonical issue positions.
#[unsafe(no_mangle)]
pub extern "C" fn validation_prepare(options_length: usize) -> i32 {
    STATE.with(|cell| { let mut state = cell.borrow_mut(); state.session = None; state.skipped.clear();
        let result = (|| {
            if options_length > 65536 || options_length > state.input.len() { return Err("Invalid validation options.".into()); }
            let options: sbml4humans_core::SourceOptions = serde_json::from_slice(&state.input[..options_length]).map_err(|e| e.to_string())?;
            let prepared = sbml4humans_core::prepare(&state.input[options_length..], &options).map_err(|e| e.to_string())?;
            let indices = prepared.indices().map_err(|e| e.to_string())?;
            let mut sources = Vec::new(); let mut locations = Vec::new();
            std::fs::create_dir_all("/validation").map_err(|e| e.to_string())?;
            for (number, (entry, index)) in prepared.entries.into_iter().zip(indices).enumerate() {
                if index.expanded_size.is_some_and(|size| size > options.max_expanded_elements as u128) {
                    state.skipped.insert(sbml4humans_core::normalize_location(&entry.location).expect("admitted location"));
                }
                let path = std::path::PathBuf::from(format!("/validation/{number}.xml"));
                std::fs::write(&path, entry.xml).map_err(|e| e.to_string())?;
                locations.push(entry.location.clone());
                sources.push(ValidationSource { location: entry.location.clone(), uri: format!("/bundle/{}", entry.location.trim_start_matches("./")), content: ValidationContent::Path(path),
                    positions: ElementPositions { document_pk: "document/SBMLDocument:document".into(), elements: index.positions.into_iter().map(|(line,column,key)| (line,column,0,key)).collect() } });
            }
            let session = ValidationSession::from_report(sources).map_err(|e| e.to_string())?;
            state.session = Some(session);
            Ok(serde_json::json!({"locations":locations,"packages":sbml4humans_libsbml::registered_packages()}))
        })(); state.input.clear(); publish(&mut state,result)
    })
}
/// Validate one entry, allowing the host to preserve results before a timeout.
#[unsafe(no_mangle)]
pub extern "C" fn validation_entry() -> i32 {
    STATE.with(|cell| { let mut state = cell.borrow_mut();
        let result = (|| {
            let location = std::str::from_utf8(&state.input).map_err(|e| e.to_string())?.to_owned();
            let skipped = sbml4humans_core::normalize_location(&location).is_some_and(|name| state.skipped.contains(&name));
            let session = state.session.as_mut().ok_or("Validation has not been prepared.")?;
            let issues = session.issues(&location, !skipped).map_err(|e| e.to_string())?;
            Ok(serde_json::json!({"issues":issues,"skipped": if skipped {Some("expandedSize")} else {None}}))
        })(); state.input.clear(); publish(&mut state,result)
    })
}
/// Return documentation from the exact same pinned validation tables.
#[unsafe(no_mangle)]
pub extern "C" fn validation_rule(code: u32) -> i32 {
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let result = sbml4humans_libsbml::validation_rule(code)
            .map_err(|e| e.to_string())
            .and_then(|rule| serde_json::to_value(rule).map_err(|e| e.to_string()));
        publish(&mut state, result)
    })
}
/// Address of the current result, valid until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn validation_output_ptr() -> *const u8 {
    STATE.with(|cell| cell.borrow().output.as_ptr())
}
/// Length of the current result.
#[unsafe(no_mangle)]
pub extern "C" fn validation_output_len() -> usize {
    STATE.with(|cell| cell.borrow().output.len())
}

fn main() {}
