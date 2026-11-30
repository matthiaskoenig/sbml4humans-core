//! Lazy equation generation for a canonical authored model, with one confined comp root.
use crate::{Report, SourceDocument, source::Context};
use sbml4humans_model::{Model, packages::children};
use sbmlsim_ode::ModelResolver;
use serde_json::{Value, json};
use std::borrow::Cow;

struct Scope<'a> {
    sources: &'a [SourceDocument<'a>],
    reports: Vec<Report>,
    context: Context<'a>,
    entry: usize,
    position: usize,
    expanded: Option<u128>,
    budget: usize,
}

impl<'a> Scope<'a> {
    fn new(
        sources: &'a [SourceDocument<'a>],
        locations: &[&str],
        entry: usize,
        pk: Option<&str>,
        budget: usize,
    ) -> Result<Self, String> {
        let source = sources
            .get(entry)
            .ok_or("The source has no selected model entry.")?;
        let reports = sources
            .iter()
            .map(|s| crate::build::indexed(s.document).map(|(r, _)| r))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let position = if let Some(pk) = pk {
            reports[entry]
                .models
                .iter()
                .position(|m| m.sbase.pk == pk)
                .ok_or("The selected model does not belong to this source entry.")?
        } else {
            0
        };
        source
            .document
            .models()
            .nth(position)
            .ok_or("The source has no selected model.")?;
        let context = Context::new(sources, &reports, locations, budget);
        let graphs = crate::links::build_many(&reports, sources);
        let expanded = crate::source::expanded_sizes_from(
            &reports,
            &context,
            &graphs,
            Some((entry, position)),
        )[entry];
        Ok(Self {
            sources,
            reports,
            context,
            entry,
            position,
            expanded,
            budget,
        })
    }
    fn root(&self) -> &'a Model {
        self.sources[self.entry]
            .document
            .models()
            .nth(self.position)
            .unwrap()
    }
    fn check_budget(&self) -> Result<(), String> {
        if let Some(size) = self.expanded.filter(|size| *size > self.budget as u128) {
            return Err(format!(
                "The selected model expands to {size} elements, more than the {} element budget.",
                self.budget
            ));
        }
        Ok(())
    }
    fn model(&self) -> Result<Cow<'a, Model>, String> {
        self.check_budget()?;
        let model = self.root();
        if children(&model.element, "comp", "listOfSubmodels").is_empty() {
            return Ok(Cow::Borrowed(model));
        }
        sbmlsim_ode::flatten_model(
            self.sources[self.entry].document,
            model,
            Some((&self.context as &dyn ModelResolver<'a>, self.entry)),
        )
        .map(Cow::Owned)
    }
}

/// Generate only the selected model's equations; analysis errors retain its canonical scope.
pub fn model_math(
    sources: &[SourceDocument<'_>],
    locations: &[&str],
    entry: usize,
    pk: Option<&str>,
    budget: usize,
    expansion: bool,
) -> Result<Value, String> {
    let scope = Scope::new(sources, locations, entry, pk, budget)?;
    let target = &scope.reports[entry].models[scope.position];
    let result = (|| {
        let mut links = crate::odes::links(target);
        if children(&scope.root().element, "comp", "listOfSubmodels").is_empty() {
            links.rules.extend(
                target
                    .list_of_rules
                    .iter()
                    .enumerate()
                    .map(|(i, r)| (i, r.sbase.pk.clone())),
            );
        }
        let model = scope.model()?;
        let normalized = sbmlsim_ode::normalize(scope.sources[entry].document, &model);
        if expansion {
            sbmlsim_ode::typeset_with_expansion(&normalized, &links)
        } else {
            sbmlsim_ode::typeset(&normalized, &links)
        }
    })();
    Ok(match result {
        Ok(system) => json!({"modelPk":target.sbase.pk,"odeSystem":system,"odeError":null}),
        Err(error) => json!({"modelPk":target.sbase.pk,"odeSystem":null,"odeError":error}),
    })
}

/// Export the selected authored model, including its own nested composition.
pub fn export_scoped_model(
    sources: &[SourceDocument<'_>],
    locations: &[&str],
    entry: usize,
    pk: &str,
    format: &str,
    simulator: bool,
    budget: usize,
) -> Result<sbmlsim_ode::Export, String> {
    let scope = Scope::new(sources, locations, entry, Some(pk), budget)?;
    let model = scope.model()?;
    sbmlsim_ode::render_model(
        scope.sources[entry].document,
        &model,
        format,
        &sbmlsim_ode::RenderOptions {
            simulator,
            ..Default::default()
        },
    )
}

/// Validate model identity and expansion before exposing its admitted source to a converter.
pub fn selected_model_id(
    sources: &[SourceDocument<'_>],
    locations: &[&str],
    entry: usize,
    pk: &str,
    budget: usize,
) -> Result<Option<String>, String> {
    let scope = Scope::new(sources, locations, entry, Some(pk), budget)?;
    scope.check_budget()?;
    Ok(scope.root().element.id.clone())
}
