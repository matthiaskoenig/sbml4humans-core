const latexNumber = /^(?:-?(?:\d+(?:\.\d+)?(?: \\times 10\^\{-?\d+\})?|10\^\{-?\d+\}|\\infty)|\\mathrm\{NaN\})$/;

const namespaceQualifier = JSON.stringify([{ qualifier: "BQB_IS", resources: ["https://identifiers.org/uniprot/P03023"], nested: [] }]);

/** Project intentional equation additions into the immutable historical Python contract. */
export function legacyReport(value, expected) {
  if (Array.isArray(value)) return value.map((item, index) => legacyReport(item, expected?.[index]));
  if (!value || typeof value !== "object") return value;
  const result = Object.fromEntries(Object.entries(value).map(([key, item]) => [key, legacyReport(item, expected?.[key])]));
  if (result.odeSystem && expected?.odeSystem === null && expected.odeError?.startsWith("The math 'delay(")) {
    if (result.odeError !== null || !result.odeSystem.exportWarnings?.some(item => item.kind === "delay") || !JSON.stringify(result.odeSystem).includes("operatorname{delay}")) throw new Error("Delay equations must render with an executable export warning");
    result.odeSystem = null;
    result.odeError = expected.odeError;
  }
  if (result.odeSystem && expected?.odeSystem && !("exportWarnings" in expected.odeSystem)) {
    const system = result.odeSystem;
    system.unsupported = [...system.unsupported.filter(item => item.kind !== "algebraic variable matching"), ...(system.exportWarnings ?? [])];
    delete system.exportWarnings;
    delete system.algebraic;
    delete system.expansionPlan;
    system.initial = system.initial.filter(row => row.origin !== "initial_value" || row.lines.length !== 1 || !latexNumber.test(row.lines[0]));
    if (JSON.stringify([...system.unsupported].sort((a,b) => JSON.stringify(a).localeCompare(JSON.stringify(b)))) === JSON.stringify([...expected.odeSystem.unsupported].sort((a,b) => JSON.stringify(a).localeCompare(JSON.stringify(b))))) {
      system.unsupported = expected.odeSystem.unsupported;
    }
  }
  if (result.id === "alternate_prefix" && Array.isArray(expected?.cvterms) && expected.cvterms.length === 0) {
    // sbmlsim-core 0.102.0 reads a BioModels qualifier by its namespace URI, so `bio:is` is the
    // term `bqbiol:is` is; libSBML compares the prefix and drops it.
    if (JSON.stringify(result.cvterms) !== namespaceQualifier) throw new Error(`A qualifier of the BioModels namespace must be read under any prefix: ${JSON.stringify(result.cvterms)}`);
    result.cvterms = [];
  }
  if (expected && !("conversions" in expected) && result.conversions) {
    for (const [location, conversion] of Object.entries(result.conversions)) {
      if (conversion.sourceFormat !== "CellML" || !Array.isArray(result.reports?.[location]?.report.models)) throw new Error("Invalid additional CellML report");
      if (!expected.reports?.[location]) delete result.reports[location];
    }
    delete result.conversions;
  }
  return result;
}
