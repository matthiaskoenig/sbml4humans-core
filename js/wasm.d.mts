import type { Report, ReportResponse } from "./report.js";
import type { Input, WasmSource, SourceOptions, EquationExpansionOptions, ExpandedEquation, ScopedMathOptions, ScopedModelMath, ExportOptions, ModelExport } from "./index.mjs";
export interface SynchronousReader {
  report(source: Input): Report;
  source(source: Input, options?: Omit<SourceOptions, "signal" | "transfer">): ReportResponse;
  export(input: Input, options: ExportOptions): ModelExport;
  scopedMath(source: Input, options: Omit<ScopedMathOptions, "signal" | "transfer">): ScopedModelMath;
  expandEquations(plan: string, options: Omit<EquationExpansionOptions, "signal">): ExpandedEquation[];
  release(): void;
}
export function compileReader(source?: WasmSource): Promise<WebAssembly.Module>;
export function instantiateReader(source?: WasmSource): Promise<SynchronousReader>;
