import type { Report, ReportResponse, OdeSystem } from "./report.js";
export type { Report } from "./report.js";
export type Input = string | ArrayBuffer | ArrayBufferView;
export type WasmSource = WebAssembly.Module | BufferSource | URL | string;
export interface ReportOptions {
  signal?: AbortSignal;
  /** Transfer a complete ArrayBuffer; the caller relinquishes ownership. */
  transfer?: boolean;
}
export interface Reader {
  report(input: Input, options?: ReportOptions): Promise<Report>;
  source(input: Input, options?: SourceOptions): Promise<ReportResponse>;
  scopedMath(input: Input, options: ScopedMathOptions): Promise<ScopedModelMath>;
  export(input: Input, options: ExportOptions): Promise<ModelExport>;
  expandEquations(plan: string, options: EquationExpansionOptions): Promise<ExpandedEquation[]>;
  /** Terminate the worker and reject outstanding requests with AbortError. */
  dispose(): void;
}
export interface ReaderOptions {
  source?: WasmSource;
  workerFactory?: () => Worker;
}
/** Create an isolated worker using the import-free Rust WASM report pipeline. */
export function createReader(options?: ReaderOptions): Promise<Reader>;

/** Options apply independently to each complete source request. */
export interface SourceOptions extends ReportOptions {
  uid?: string;
  location?: string;
  maxExpandedElements?: number;
  includeExpansionPlan?: boolean;
  limits?: {
    maxContentSize?: number;
    maxArchiveEntries?: number;
    maxCompressionRatio?: number;
    compressionRatioMinSize?: number;
  };
}

export interface EquationExpansionOptions {
  signal?: AbortSignal;
  section: "odes" | "reactions";
  start: number;
  count: number;
  inlineRates: boolean;
  inlineAssignments: boolean;
}

export interface ExpandedEquation {
  position: number;
  /** A null value leaves the compact row visible if expansion exceeded a limit. */
  lines: string[] | null;
}

export interface ScopedMathOptions extends SourceOptions {
  entry: string;
  model: string;
}
export interface ScopedModelMath {
  modelPk: string;
  odeSystem: OdeSystem | null;
  odeError: string | null;
}

export interface ExportOptions extends SourceOptions {
  format: string;
  entry?: string;
  model?: string;
  simulator?: boolean;
}
export interface ModelExport { filename: string; content: string; }
