import assert from "node:assert/strict";
import test, { before } from "node:test";
import { legacyReport } from "./legacy.mjs";
const assertReport = (actual, expected, message) => assert.deepEqual(legacyReport(actual, expected), expected, message);
import { readFile } from "node:fs/promises";
import { gzipSync } from "node:zlib";
import { createReader } from "../index.mjs";
import { compileReader, instantiateReader } from "../wasm.mjs";

const source = await readFile(new URL("../../testdata/level2_graph_units.xml", import.meta.url));
const oracle = JSON.parse(await readFile(new URL("../../testdata/oracles/level2_graph_units.json", import.meta.url), "utf8"));
let module;
before(async () => { module = await compileReader(); });

test("the real WASM artifact has no host imports", () => {
  assertReport(WebAssembly.Module.imports(module), []);
});
test("WASM preserves every report field and survives invalid input", async () => {
  const reader = await instantiateReader(module);
  assert.throws(() => reader.report("not XML"), { kind: "malformed" });
  assertReport(reader.report(source), oracle);
  reader.release();
  assertReport(reader.report(source), oracle);
});
test("worker parsing preserves caller buffers and does not retain a failed request", async () => {
  const reader = await createReader({ source: module });
  try {
    await assert.rejects(reader.report("not XML"), { kind: "malformed" });
    const input = new Uint8Array(source);
    assertReport(await reader.report(input), oracle);
    assert.equal(input.byteLength, source.byteLength);
  } finally { reader.dispose(); }
});
test("abort replaces the active worker and resumes other queued reports", async () => {
  const reader = await createReader({ source: module });
  try {
    const controller = new AbortController();
    const first = reader.report(source, { signal: controller.signal });
    const rejected = assert.rejects(first, { name: "AbortError" });
    const next = reader.report(source);
    controller.abort();
    await rejected;
    assertReport(await next, oracle);
  } finally { reader.dispose(); }
});
test("cancelled queued requests and disposal settle every outstanding promise", async () => {
  const reader = await createReader({ source: module });
  const first = reader.report(source);
  const firstRejected = assert.rejects(first, { name: "AbortError" });
  const controller = new AbortController();
  const queued = reader.report(source, { signal: controller.signal });
  const queuedRejected = assert.rejects(queued, { name: "AbortError" });
  controller.abort();
  reader.dispose();
  await Promise.all([firstRejected, queuedRejected]);
  await assert.rejects(reader.report(source), /disposed/);
});
test("an incompatible artifact rejects creation instead of leaving requests pending", async () => {
  const empty = await WebAssembly.compile(new Uint8Array([0,97,115,109,1,0,0,0]));
  await assert.rejects(createReader({ source: empty }), /missing report_alloc/);
});

test("every standalone oracle matches through the real WASM worker, plain and gzip", async () => {
  const manifest = JSON.parse(await readFile(new URL("../../testdata/oracles/MANIFEST.json", import.meta.url)));
  const reader = await createReader({ source: module });
  try {
    for (const entry of manifest.files) {
      const xml = await readFile(new URL(`../../testdata/${entry.source}`, import.meta.url));
      const expected = JSON.parse(await readFile(new URL(`../../testdata/oracles/${entry.fixture}`, import.meta.url)));
      assertReport(await reader.report(xml), expected, entry.source);
      assertReport(await reader.report(gzipSync(xml)), expected, `${entry.source} (gzip)`);
    }
    await assert.rejects(reader.report(new Uint8Array([31, 139, 8])), { kind: "malformed" });
    assertReport(await reader.report(source), oracle);
  } finally { reader.dispose(); }
});

test("complete OMEX envelopes preserve manifest, external links and equations", async () => {
  const manifest = JSON.parse(await readFile(new URL("../../testdata/sources/MANIFEST.json", import.meta.url)));
  const { gunzipSync } = await import("node:zlib");
  const reader = await createReader({ source: module });
  try {
    for (const entry of manifest.files) {
      const input = await readFile(new URL(`../../testdata/sources/${entry.source}`, import.meta.url));
      const expected = JSON.parse(gunzipSync(await readFile(new URL(`../../testdata/sources/${entry.report}`, import.meta.url))));
      const result = await reader.source(input, { uid: "", ...(entry.budget === undefined ? {} : { maxExpandedElements: entry.budget }) });
      for (const value of Object.values(result.reports)) value.debug.jsonReportTime = "0.0 [s]";
      assertReport(result, expected, entry.origin);
    }
    await assert.rejects(reader.source(source, { limits: { maxContentSize: 1 } }), { kind: "refused" });
    const result = await reader.source(source);
    assert.match(result.uid, /^[a-f0-9]{32}$/);
    assertReport(result.reports["./model.xml"].report, oracle);
    assertReport(await reader.report(source), oracle);
  } finally { reader.dispose(); }
});

test("text encoding stays in the worker rather than blocking its caller", async () => {
  const reader = await createReader({ source: module });
  const Encoder = globalThis.TextEncoder;
  globalThis.TextEncoder = class { encode() { throw new Error("Main-thread text encoding"); } };
  try {
    const result = await reader.source(source.toString("utf8"));
    assertReport(result.reports["./model.xml"].report, oracle);
  } finally { globalThis.TextEncoder = Encoder; reader.dispose(); }
});

test("a worker expands a page of equations from an opted-in report", async () => {
  const xml = await readFile(new URL("../../testdata/reaction.xml", import.meta.url));
  const reader = await createReader({ source: module });
  try {
    const system = (await reader.source(xml, {
      includeExpansionPlan: true,
    })).reports["./model.xml"].report.odeSystem;
    const compact = (await reader.source(xml)).reports["./model.xml"].report.odeSystem;
    assert.equal(compact.expansionPlan, undefined);
    assertReport(system.odes, compact.odes);
    assert.equal(typeof system.expansionPlan, "string");
    const rows = await reader.expandEquations(system.expansionPlan, {
      section: "odes", start: 0, count: 1, inlineRates: true, inlineAssignments: false,
    });
    assert.equal(rows.length, 1);
    assert.equal(rows[0].position, 0);
    assert.match(rows[0].lines.join(" "), /Species:x/);
    assert.doesNotMatch(rows[0].lines.join(" "), /Reaction:v1/);
  } finally {
    reader.dispose();
  }
});

test("scoped equations use the canonical definition through both WASM APIs", async () => {
  const xml = await readFile(new URL("../../crates/core/tests/standard_comp.xml", import.meta.url));
  const options = {entry: "./model.xml", model: "standard_decay/Model:standard_decay", includeExpansionPlan: true};
  const direct = await instantiateReader(module);
  const worker = await createReader({source: module});
  try {
    const expected = direct.scopedMath(xml, options);
    assert.equal(expected.modelPk, options.model);
    assert.equal(expected.odeError, null);
    assert.equal(expected.odeSystem.odes.length, 1);
    assert.equal(expected.odeSystem.odes[0].variable, "standard_decay/Parameter:x");
    const [initial] = expected.odeSystem.initial;
    assert.equal(expected.odeSystem.initial.length, 1);
    assert.equal(initial.variable, "standard_decay/Parameter:x");
    assert.equal(initial.origin, "initial_value");
    assert.deepEqual(initial.lines, ["2"]);
    const scoped = await worker.scopedMath(xml, options);
    assertReport(scoped, expected);

    const root = (await worker.source(xml)).reports["./model.xml"].report.odeSystem.initial;
    assert.equal(root.length, 3);
    assert.deepEqual(root.find(row => row.variable === "parent/Parameter:p").lines, ["99"]);
    const instances = root.filter(row => row.variable === null);
    assert.deepEqual(instances.map(row => row.lines), [["2"], ["2"]]);
    assert.notEqual(instances[0].lhs, instances[1].lhs);
    await assert.rejects(worker.scopedMath(xml, {...options, model: "not-a-model"}));
    assertReport(await worker.scopedMath(xml, options), expected);
  } finally { direct.release(); worker.dispose(); }
});

test("worker model exports retain canonical selection and reject invalid requests", async () => {
  const reader = await createReader({source:module});
  try {
    const result=await reader.export(source,{format:"python"});
    assert.ok(result.filename.endsWith(".py"));
    assert.match(result.content,/sbmlsim/);
    const report=await reader.source(source,{includeExpansionPlan:true});
    const entry=Object.keys(report.reports)[0];
    const model=report.reports[entry].report.models[0].pk;
    const math=await reader.export(source,{format:"math",entry,model});
    assert.equal(JSON.parse(math.content).modelPk,model);
    await assert.rejects(reader.export(source,{format:"python",entry:"./absent.xml"}),/no SBML entry/);
    const admitted=JSON.parse((await reader.export(source,{format:"browser-source"})).content);
    assert.equal(admitted.location,"/sources/0.xml");
    assert.ok(admitted.documents[0].xml.includes("l2_units"));
  } finally {reader.dispose();}
});
