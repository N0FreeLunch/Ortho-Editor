import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { execFileSync, spawn } from "node:child_process";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const frontendDir = path.resolve(__dirname, "..");
const repoRoot = path.resolve(frontendDir, "..");

function bootHeadlessElm() {
  const bundlePath = path.join(frontendDir, "build", "headless.js");
  const code = fs.readFileSync(bundlePath, "utf8");
  const sandbox = {
    console,
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
  };
  sandbox.globalThis = sandbox;
  sandbox.window = sandbox;
  sandbox.self = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox);

  const sentIntents = [];
  const snapshots = [];
  const normalize = (v) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));
  const app = sandbox.Elm.HeadlessHarness.init({ flags: null });
  app.ports.sendIntent.subscribe((intent) => sentIntents.push(normalize(intent)));
  app.ports.emitHarnessSnapshot.subscribe((snap) => snapshots.push(normalize(snap)));

  const flush = () => new Promise((resolve) => setTimeout(resolve, 10));

  return { app, sentIntents, snapshots, flush };
}

function loadRealFixtureEnvelope(filename) {
  const fixturePath = path.join(frontendDir, "tests", "fixtures", filename);
  const session = JSON.parse(fs.readFileSync(fixturePath, "utf8"));
  return {
    ok: true,
    session,
    rejection: null,
  };
}

test("ManufactureItem preserves explicit roll input and rejects malformed supplied rolls", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const spec = { code: "cap", kind: { ManufactureMagic: { prefixId: 144, suffixId: null } } };
  const command = (recipe) => app.ports.receiveHarnessCommand.send({
    kind: "ManufactureItem", spec: recipe, targetContainer: "SpawnInventory"
  });
  for (const roll of [
    "RollMinimum",
    "RollMaximum",
    { RollAffixes: { maximum: false, slots: [{ slot: 0, values: [[1, 27]] }] } },
    { RollSet: { primary: [[1,15],[2,15]], bonuses: [[[1,22]],[[1,25]],[],[],[]] } },
    { RollRuneword: { values: [[1,5],[2,77],[3,15],[4,50],[5,1]] } },
    { RollCrafted: { fixed: [[1,2],[2,15],[3,4]], maximum: false, slots: [{ slot: 0, values: [[1, 27]] }] } },
    { RollSuperior: { values: [[1,13],[2,12]] } }
  ]) {
    command({ ...spec, roll });
    await flush();
    assert.deepEqual(sentIntents.at(-1).ManufactureItem.spec.roll, roll);
  }
  command(spec);
  await flush();
  assert.equal(sentIntents.at(-1).ManufactureItem.spec.roll, "RollMaximum");
  const emitted = sentIntents.length;
  for (const roll of [
    null, "unknown", 1,
    { RollSet: { primary: [[1,15]], bonuses: null } },
    { RollSet: { primary: [[1]], bonuses: [] } },
    { RollSet: { primary: [], bonuses: [[1,22]] } },
    { RollSet: { primary: [], bonuses: [[[1,"22"]]] } },
    { RollRuneword: {} },
    { RollRuneword: { values: null } },
    { RollRuneword: { values: [[2,"77"]] } },
    { RollCrafted: { maximum: false, slots: [] } },
    { RollCrafted: { fixed: [[1,2]], maximum: "false", slots: [] } },
    { RollCrafted: { fixed: [[1,2]], maximum: false, slots: [{ slot: 0, values: [[1, "27"]] }] } },
    { RollSuperior: {} },
    { RollSuperior: { values: [[1, "13"]] } },
    { RollAffixes: { slots: [] } },
    { RollAffixes: { maximum: "false", slots: [] } },
    { RollAffixes: { maximum: false, slots: [{ slot: 0, values: [[1, "27"]] }] } }
  ]) {
    command({ ...spec, roll });
    await flush();
    assert.equal(sentIntents.length, emitted, JSON.stringify(roll));
    assert.equal(typeof snapshots.at(-1).decodeError, "string");
  }
});

test("ManufactureItem validates supplied optional fields before emitting", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const spec = { code: "cap", kind: "ManufactureNormal", roll: "RollMinimum" };
  const command = async (recipe, target = "SpawnInventory") => {
    app.ports.receiveHarnessCommand.send({ kind: "ManufactureItem", spec: recipe, targetContainer: target });
    await flush();
  };
  for (const [field, saved, value] of [
    ["itemLevel", "item_level", 4], ["quantity", "quantity", 5],
    ["ethereal", "ethereal", false], ["sockets", "sockets", 0],
    ["automagicRowId", "automagic_row_id", 0], ["staffmods", "staffmods", []],
    ["quantity", "quantity", null], ["itemLevel", "item_level", null],
    ["sockets", "sockets", null], ["automagicRowId", "automagic_row_id", null]
  ]) {
    await command({ ...spec, [field]: value });
    assert.deepEqual(sentIntents.at(-1).ManufactureItem.spec[saved], value);
  }
  await command({ ...spec, staffmods: [{ skillId: 36, bonus: 2 }] });
  assert.deepEqual(sentIntents.at(-1).ManufactureItem.spec.staffmods, [{ skill_id: 36, bonus: 2 }]);
  for (const kind of [
    { ManufactureMagic: {} }, { ManufactureRare: {} }, { ManufactureCrafted: { recipeId: 80 } }
  ]) {
    await command({ ...spec, kind });
    assert.equal(Object.keys(sentIntents.at(-1).ManufactureItem.spec.kind)[0], Object.keys(kind)[0]);
  }
  const count = sentIntents.length;
  app.ports.receiveHarnessCommand.send({ kind: "ManufactureItem", spec: { kind: "ManufactureNormal" } });
  await flush();
  assert.deepEqual(sentIntents.at(-1).ManufactureItem, {
    spec: {
      code: "", kind: "ManufactureNormal", roll: "RollMaximum", item_level: null,
      quantity: null, ethereal: false, sockets: null, staffmods: [], automagic_row_id: null, graphics: null
    },
    target_container: "SpawnAuto"
  });
  const countWithDefaults = count + 1;
  for (const patch of [
    { quantity: "5" }, { itemLevel: "4" }, { sockets: false }, { automagicRowId: [] },
    { ethereal: "false" }, { ethereal: null }, { code: 7 }, { code: null },
    { staffmods: null }, { staffmods: {} }, { staffmods: [{ skillId: 36, bonus: "2" }] },
    { kind: { ManufactureMagic: { prefixId: "144" } } },
    { kind: { ManufactureMagic: { suffixId: [] } } },
    { kind: { ManufactureRare: { prefixIds: "144" } } },
    { kind: { ManufactureRare: { suffixIds: [null] } } },
    { kind: { ManufactureCrafted: { recipeId: 80, prefixIds: null } } },
    { kind: { ManufactureCrafted: { recipeId: 80, suffixIds: ["378"] } } }
  ]) {
    await command({ ...spec, ...patch });
    assert.equal(sentIntents.length, countWithDefaults, JSON.stringify(patch));
    assert.equal(typeof snapshots.at(-1).decodeError, "string");
  }
  for (const target of [null, "unknown", 1]) {
    await command(spec, target);
    assert.equal(sentIntents.length, countWithDefaults);
    assert.equal(typeof snapshots.at(-1).decodeError, "string");
  }
});

test("ManufactureItem forwards explicit Unique template slots and rejects malformed values", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const spec = { code: "", kind: { ManufactureUnique: { uniqueId: 129 } }, itemLevel: 52 };
  const roll = { RollUnique: { values: [[1,40],[2,15],[3,15],[4,30],[5,10],[6,10],[7,161]] } };
  const command = async (policy) => {
    app.ports.receiveHarnessCommand.send({ kind: "ManufactureItem", spec: { ...spec, roll: policy }, targetContainer: "SpawnInventory" });
    await flush();
  };
  await command(roll);
  assert.equal(sentIntents.length, 1);
  assert.deepEqual(sentIntents[0].ManufactureItem.spec.roll, roll);
  for (const invalid of [{ RollUnique: {} }, { RollUnique: { values: null } }, { RollUnique: { values: [[7,"161"]] } }]) {
    await command(invalid);
    assert.equal(sentIntents.length, 1);
    assert.equal(typeof snapshots.at(-1).decodeError, "string");
  }
});

test("ManufactureItem preserves optional graphic indices including zero", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const spec = { code: "rin", kind: { ManufactureMagic: { prefixId: null, suffixId: 740 } } };
  for (const graphics of [0, 4, null]) {
    app.ports.receiveHarnessCommand.send({ kind: "ManufactureItem", spec: { ...spec, graphics } });
    await flush();
    assert.equal(sentIntents.at(-1).ManufactureItem.spec.graphics, graphics);
  }
  for (const graphics of ["0", {}, []]) {
    app.ports.receiveHarnessCommand.send({ kind: "ManufactureItem", spec: { ...spec, graphics } });
    await flush();
    assert.equal(sentIntents.length, 3);
    assert.equal(typeof snapshots.at(-1).decodeError, "string");
  }
});

test("ManufactureItem requires exactly two integer operands in every source roll tuple", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const variants = [
    {
      code: "", itemLevel: 52, kind: { ManufactureUnique: { uniqueId: 129 } },
      roll: { RollUnique: { values: [[1,40],[2,15],[3,15],[4,30],[5,10],[6,10],[7,161]] } },
      values: (roll) => roll.RollUnique.values
    },
    {
      code: "cap", itemLevel: 4, kind: { ManufactureMagic: { prefixId: 144, suffixId: null } },
      roll: { RollAffixes: { maximum: false, slots: [{ slot: 0, values: [[1,27]] }] } },
      values: (roll) => roll.RollAffixes.slots[0].values
    }
  ];
  for (const variant of variants) {
    const command = async (roll) => {
      app.ports.receiveHarnessCommand.send({
        kind: "ManufactureItem",
        spec: { code: variant.code, kind: variant.kind, itemLevel: variant.itemLevel, roll },
        targetContainer: "SpawnInventory"
      });
      await flush();
    };
    await command(variant.roll);
    assert.deepEqual(sentIntents.at(-1).ManufactureItem.spec.roll, variant.roll);
    const count = sentIntents.length;
    const original = variant.values(variant.roll).at(-1);
    for (const pair of [
      [], original.slice(0,1), [...original,42], [...original,42,0],
      null, [original[0], String(original[1])]
    ]) {
      const roll = JSON.parse(JSON.stringify(variant.roll));
      const values = variant.values(roll);
      values[values.length - 1] = pair;
      await command(roll);
      assert.equal(sentIntents.length, count, JSON.stringify(roll));
      assert.equal(typeof snapshots.at(-1).decodeError, "string");
    }
  }
});

test("HeadlessHarness loads TESTDRUID fixture and emits Cycle 1 marquee/merc/temp intents", async () => {
  const { app, sentIntents, snapshots, flush } = bootHeadlessElm();
  const druidEnv = loadRealFixtureEnvelope("testdruid_anya.session.json");
  await flush();

  app.ports.receiveSessionEnvelope.send(druidEnv);
  await flush();
  const loadedSnap = snapshots.at(-1);
  assert.equal(loadedSnap.hasSession, true);
  assert.equal(loadedSnap.charName, "TESTDRUID");
  assert.equal(loadedSnap.dirty, false);
  assert.equal(loadedSnap.decodeError, null);
  assert.equal(loadedSnap.activeView, "ViewB");
  assert.equal(loadedSnap.mercLevel, 28);
  assert.equal(loadedSnap.mercAct, 2);
  assert.equal(loadedSnap.mercPersistenceSupported, true);
  assert.equal(loadedSnap.exportSupported, true);

  app.ports.receiveHarnessCommand.send({ kind: "SwitchView", view: "ViewA" });
  await flush();
  assert.equal(snapshots.at(-1).activeView, "ViewA");
  app.ports.receiveHarnessCommand.send({ kind: "SelectContainerFilter", filter: "stash" });
  await flush();
  assert.equal(snapshots.at(-1).containerFilter, "stash");
  assert.equal(sentIntents.length, 0);

  app.ports.receiveHarnessCommand.send({ kind: "SelectMercAct", actIndex: 5 });
  await flush();
  assert.deepEqual(sentIntents.at(-1), { SelectMercAct: { act_index: 5 } });

  app.ports.receiveHarnessCommand.send({ kind: "AdjustMercLevel", delta: 5 });
  await flush();
  assert.deepEqual(sentIntents.at(-1), { SetMercLevel: { level: 33 } });

  // Marquee Activate (green) -> re-click cancels -> Deactivate (red) drag selection -> commit batch
  app.ports.receiveHarnessCommand.send({ kind: "TogglePaintMode", mode: "Activate" });
  await flush();
  assert.equal(snapshots.at(-1).paintMode, "Activate");

  app.ports.receiveHarnessCommand.send({ kind: "TogglePaintMode", mode: "Activate" });
  await flush();
  assert.equal(snapshots.at(-1).paintMode, null);

  app.ports.receiveHarnessCommand.send({ kind: "TogglePaintMode", mode: "Deactivate" });
  await flush();
  app.ports.receiveHarnessCommand.send({
    kind: "BeginMarquee",
    dragKind: "DragQuests",
    x: 12,
    y: 16,
    ids: ["a1q1"],
  });
  await flush();
  app.ports.receiveHarnessCommand.send({
    kind: "MoveMarquee",
    x: 140,
    y: 90,
    ids: ["a1q1", "a1q2"],
  });
  await flush();
  assert.deepEqual(snapshots.at(-1).marqueeTargets, ["a1q1", "a1q2"]);

  app.ports.receiveHarnessCommand.send({
    kind: "ExtendMarquee",
    dragKind: "DragQuests",
    id: "a1q3",
  });
  await flush();
  assert.deepEqual(snapshots.at(-1).marqueeTargets, ["a1q1", "a1q2", "a1q3"]);

  app.ports.receiveHarnessCommand.send({ kind: "CommitMarquee", difficulty: "Normal" });
  await flush();
  assert.equal(snapshots.at(-1).marqueeTargets, null);
  assert.deepEqual(sentIntents.at(-1), {
    SetQuestsBatch: {
      difficulty: "Normal",
      keys: ["a1q1", "a1q2", "a1q3"],
      completed: false,
    },
  });

  const intentCountAfterCommit = sentIntents.length;
  app.ports.receiveHarnessCommand.send({
    kind: "BeginMarquee",
    dragKind: "DragWaypoints",
    x: 12,
    y: 16,
    ids: ["0"],
  });
  await flush();
  assert.deepEqual(snapshots.at(-1).marqueeTargets, ["0"]);

  app.ports.receiveHarnessCommand.send({
    kind: "SelectProgressionDifficulty",
    difficulty: "Nightmare",
  });
  await flush();
  assert.equal(snapshots.at(-1).paintMode, "Deactivate");
  assert.equal(snapshots.at(-1).marqueeTargets, null);
  app.ports.receiveHarnessCommand.send({ kind: "CommitMarquee", difficulty: "Nightmare" });
  await flush();
  assert.equal(sentIntents.length, intentCountAfterCommit);

  app.ports.receiveHarnessCommand.send({ kind: "ToggleAllDiffQuests" });
  await flush();
  assert.deepEqual(sentIntents.at(-1), { SetAllDiffQuests: { completed: true } });

  app.ports.receiveHarnessCommand.send({ kind: "ClearTempInventory" });
  await flush();
  assert.equal(sentIntents.at(-1), "ClearTempInventory");

  app.ports.receiveSessionEnvelope.send({
    ok: true,
    session: { ...druidEnv.session, dirty: true },
    rejection: null,
  });
  await flush();
  assert.equal(snapshots.at(-1).dirty, true);
});

test("HeadlessHarness also decodes amazon_10_scrolls fixture cleanly", async () => {
  const { app, snapshots, flush } = bootHeadlessElm();
  const amazonEnv = loadRealFixtureEnvelope("amazon_10_scrolls.session.json");
  await flush();

  app.ports.receiveSessionEnvelope.send(amazonEnv);
  await flush();
  const snap = snapshots.at(-1);
  assert.equal(snap.hasSession, true);
  assert.equal(snap.charName, "TESTAMAZON");
  assert.equal(snap.decodeError, null);
});

function latestProjectionSrcMtimeMs() {
  const projDir = path.join(repoRoot, "src", "projection");
  let latest = 0;
  for (const name of ["mod.rs", "host.rs"]) {
    const filePath = path.join(projDir, name);
    if (fs.existsSync(filePath)) {
      latest = Math.max(latest, fs.statSync(filePath).mtimeMs);
    }
  }
  return latest;
}

function resolveFreshHostBinary() {
  const binName = process.platform === "win32" ? "ortho_host_bridge.exe" : "ortho_host_bridge";
  const releaseBin = path.join(repoRoot, "target", "release", binName);
  const debugBin = path.join(repoRoot, "target", "debug", binName);
  const candidate = fs.existsSync(releaseBin) ? releaseBin : fs.existsSync(debugBin) ? debugBin : null;
  const srcMtime = latestProjectionSrcMtimeMs();

  if (candidate && fs.statSync(candidate).mtimeMs >= srcMtime) {
    return candidate;
  }

  execFileSync("cargo", ["build", "--release", "--bin", "ortho_host_bridge"], {
    cwd: repoRoot,
    env: { ...process.env, CARGO_INCREMENTAL: "0" },
    stdio: "inherit",
  });
  return releaseBin;
}

function spawnRustHostClient() {
  const resolvedBin = resolveFreshHostBinary();
  const child = spawn(resolvedBin, [], { cwd: repoRoot, stdio: ["pipe", "pipe", "pipe"] });

  const rl = readline.createInterface({ input: child.stdout, crlfDelay: Infinity });
  const waiters = [];
  let stderrTail = "";
  child.stderr.on("data", (chunk) => {
    stderrTail = (stderrTail + chunk.toString("utf8")).slice(-2000);
  });
  rl.on("line", (line) => {
    const next = waiters.shift();
    if (next) {
      try {
        next.resolve(JSON.parse(line));
      } catch (err) {
        next.reject(new Error(`Invalid JSON from ortho_host_bridge: ${line} (${err})`));
      }
    }
  });
  child.on("exit", (code) => {
    while (waiters.length > 0) {
      const w = waiters.shift();
      w.reject(new Error(`ortho_host_bridge exited early (${code}): ${stderrTail}`));
    }
  });

  return {
    send(payload) {
      return new Promise((resolve, reject) => {
        waiters.push({ resolve, reject });
        child.stdin.write(JSON.stringify(payload) + "\n");
      });
    },
    async close() {
      rl.close();
      if (!child.killed) {
        child.stdin.end();
      }
      await new Promise((resolve) => {
        if (child.exitCode !== null || child.signalCode !== null) {
          resolve();
          return;
        }
        const timer = setTimeout(() => {
          child.kill();
          resolve();
        }, 1500);
        child.once("exit", () => {
          clearTimeout(timer);
          resolve();
        });
      });
    },
  };
}

function createClosedLoopDriver() {
  const elm = bootHeadlessElm();
  const host = spawnRustHostClient();
  let forwardedIntentCount = 0;

  async function applyHostEnvelope(resp) {
    elm.app.ports.receiveSessionEnvelope.send(resp.envelope);
    await elm.flush();
    return elm.snapshots.at(-1);
  }

  return {
    async requestHost(payload) {
      const resp = await host.send(payload);
      const snap = await applyHostEnvelope(resp);
      return { resp, snap };
    },
    async stepCommand(cmdObj) {
      elm.app.ports.receiveHarnessCommand.send(cmdObj);
      await elm.flush();
      const pendingIntents = elm.sentIntents.slice(forwardedIntentCount);
      forwardedIntentCount = elm.sentIntents.length;

      let lastResp = null;
      for (const intent of pendingIntents) {
        lastResp = await host.send({ cmd: "dispatch_intent", intent });
        elm.app.ports.receiveSessionEnvelope.send(lastResp.envelope);
        await elm.flush();
      }
      return {
        emittedIntents: pendingIntents,
        resp: lastResp,
        snap: elm.snapshots.at(-1),
      };
    },
    async exportAndReload(label) {
      const exported = await host.send({ cmd: "export_save_hex" });
      assert.equal(exported.ok, true, `Export failed: ${exported.error?.message || JSON.stringify(exported)}`);
      assert.ok(exported.export_hex && exported.export_byte_len > 100);
      const reloaded = await host.send({
        cmd: "load_save_hex",
        label,
        hex: exported.export_hex,
      });
      assert.equal(reloaded.ok, true);
      const snap = await applyHostEnvelope(reloaded);
      return { exported, reloaded, snap };
    },
    async close() {
      await host.close();
    },
  };
}

test("Forge removes and restores one native skill key through Elm and Rust", async () => {
  const driver = createClosedLoopDriver();
  const relativePath = "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest5_ArreatSummitComplete.d2s";
  const originalHex = fs.readFileSync(path.join(repoRoot, relativePath)).toString("hex");
  const itemIndex = 17;
  const rows = (item) => item.detailed_properties.filter((p) => p.stat_id === 107).map((p) => [p.param, p.value]);
  const skillRows = (resp) => rows(resp.envelope.session.items.find((item) => item.index === itemIndex));
  try {
    const loaded = await driver.requestHost({ cmd: "load_fixture_path", path: relativePath });
    assert.equal(loaded.resp.ok, true);
    assert.deepEqual(skillRows(loaded.resp), [[231, 2], [245, 2]]);

    await driver.stepCommand({ kind: "OpenItemForgeDraft", itemIndex });
    const removed = await driver.stepCommand({ kind: "RemoveForgeProperty", itemIndex, statId: 107, param: 231 });
    assert.deepEqual(removed.emittedIntents, [{ EditItemProperty: { item_index: itemIndex, stat_id: 107, param: 231, edit: "RemoveProperty" } }]);
    assert.equal(removed.resp.ok, true);
    assert.deepEqual(rows(removed.resp.envelope.session.active_item_draft.card), [[245, 2]]);
    assert.deepEqual(skillRows(removed.resp), [[231, 2], [245, 2]]);
    const applied = await driver.stepCommand({ kind: "ApplyItemForgeDraft" });
    assert.equal(applied.resp.ok, true);
    const intermediate = await driver.exportAndReload("druid-pelt-key-removed.d2s");
    assert.deepEqual(skillRows(intermediate.reloaded), [[245, 2]]);

    await driver.stepCommand({ kind: "OpenItemForgeDraft", itemIndex });
    const restored = await driver.stepCommand({ kind: "AddItemProperty", itemIndex, statId: 107, value: 2, param: 231 });
    assert.equal(restored.resp.ok, true);
    assert.deepEqual(rows(restored.resp.envelope.session.active_item_draft.card), [[231, 2], [245, 2]]);
    const restoredApply = await driver.stepCommand({ kind: "ApplyItemForgeDraft" });
    assert.equal(restoredApply.resp.ok, true);
    const final = await driver.exportAndReload("druid-pelt-key-restored.d2s");
    assert.equal(final.exported.export_hex.toLowerCase(), originalHex);
    assert.deepEqual(skillRows(final.reloaded), [[231, 2], [245, 2]]);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 1: full multi-step browser journey across Elm HeadlessHarness and live Rust EditorSession", async () => {
  const driver = createClosedLoopDriver();
  try {
    // 1. Load real TESTDRUID save fixture into Rust host -> project to Elm
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    assert.equal(loadRes.snap.charName, "TESTDRUID");
    assert.equal(loadRes.snap.dirty, false);
    assert.equal(loadRes.snap.resDifficulty, "Normal");
    const normalFireRes = loadRes.snap.fireRes;
    const initialHellQuests = loadRes.snap.hellQuestCount;

    // 2. Seed one temporary item in host dock, switch to View A, filter stash, select item 0
    const seeded = await driver.requestHost({
      cmd: "seed_temp_item",
      card: {
        index: 99,
        code: "r01",
        name_en: "El Rune",
        name_ko: "El Rune",
        quality: "QualityNormal",
        container: "TempInventory",
        slot_label: null,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        item_level: 1,
        affix_level: 1,
        base_attributes: ["Defense: 15"],
        properties: ["+15 Defense"],
        set_name: null,
        set_pieces: [],
        piece_set_bonuses: [],
        set_bonuses: [],
        socketed_names: [],
        image_url: null,
      },
    });
    assert.equal(seeded.snap.tempCount, 1);

    const viewA = await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });
    assert.equal(viewA.emittedIntents.length, 0);
    assert.equal(viewA.snap.activeView, "ViewA");

    const filterStash = await driver.stepCommand({ kind: "SelectContainerFilter", filter: "stash" });
    assert.equal(filterStash.emittedIntents.length, 0);
    assert.equal(filterStash.snap.containerFilter, "stash");

    const selectItem = await driver.stepCommand({ kind: "SelectItem", index: 0 });
    assert.deepEqual(selectItem.emittedIntents, [{ SelectItemForMove: { item_index: 0 } }]);
    assert.equal(selectItem.snap.selectedItemIndex, 0);

    // 3. Return to View B and verify Rust re-projects Hell resistance penalty
    await driver.stepCommand({ kind: "SwitchView", view: "ViewB" });
    const hellResStep = await driver.stepCommand({ kind: "SelectResDifficulty", difficulty: "Hell" });
    assert.deepEqual(hellResStep.emittedIntents, [{ SelectResDifficulty: { difficulty: "Hell" } }]);
    assert.equal(hellResStep.snap.resDifficulty, "Hell");
    assert.ok(
      hellResStep.snap.fireRes < normalFireRes,
      `Expected Hell fire res (${hellResStep.snap.fireRes}) < Normal (${normalFireRes})`
    );
    assert.equal(hellResStep.snap.dirty, false);

    // 4. Boundary rejection & recovery via Toast & Undo Resilience
    const rejected = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: { SetMercLevel: { level: 120 } },
    });
    assert.equal(rejected.resp.ok, false);
    assert.equal(rejected.snap.rejectionCode, "merc_level_out_of_range");
    assert.match(rejected.snap.statusBanner, /merc_level_out_of_range/);
    assert.equal(rejected.snap.hasToast, true);
    assert.equal(rejected.snap.toastRawCode, "merc_level_out_of_range");
    assert.equal(rejected.snap.dirty, false);

    const dismissedToast = await driver.stepCommand({ kind: "DismissToast" });
    assert.equal(dismissedToast.snap.hasToast, false);

    const clearedBanner = await driver.stepCommand({ kind: "ClearBanner" });
    assert.equal(clearedBanner.snap.statusBanner, null);
    assert.equal(clearedBanner.snap.rejectionCode, null);

    // 5. Cycle 18: Mercenary persistence is enabled; AdjustMercLevel +5 mutates and Undo restores
    assert.equal(loadRes.snap.mercPersistenceSupported, true);
    assert.equal(loadRes.snap.exportSupported, true);
    const mercStep = await driver.stepCommand({ kind: "AdjustMercLevel", delta: 5 });
    assert.equal(mercStep.resp.ok, true);
    assert.equal(mercStep.snap.mercLevel, loadRes.snap.mercLevel + 5);
    assert.equal(mercStep.snap.dirty, true);
    const mercUndo = await driver.stepCommand({ kind: "Undo" });
    assert.equal(mercUndo.resp.ok, true);
    assert.equal(mercUndo.snap.mercLevel, loadRes.snap.mercLevel);
    assert.equal(mercUndo.snap.dirty, false);

    // 6. Green Marquee quest activation in Hell -> dirty=true
    await driver.stepCommand({ kind: "TogglePaintMode", mode: "Activate" });
    await driver.stepCommand({
      kind: "BeginMarquee",
      dragKind: "DragQuests",
      x: 10,
      y: 12,
      ids: ["a1q1"],
    });
    await driver.stepCommand({
      kind: "MoveMarquee",
      x: 120,
      y: 80,
      ids: ["a1q1", "a5q3"],
    });
    const marqueeCommit = await driver.stepCommand({ kind: "CommitMarquee", difficulty: "Hell" });
    assert.equal(marqueeCommit.snap.dirty, true);
    assert.ok(marqueeCommit.snap.hellQuestCount >= initialHellQuests + 1);

    // 7. Clear temporary inventory in View A
    await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });
    const clearedTemp = await driver.stepCommand({ kind: "ClearTempInventory" });
    assert.equal(clearedTemp.snap.tempCount, 0);

    // 8. Export binary .d2s from live Rust host and re-load to confirm persistence + checksum validity
    const { snap: reloadedSnap } = await driver.exportAndReload("scenario1-loopback.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.charName, "TESTDRUID");
    assert.ok(reloadedSnap.hellQuestCount >= initialHellQuests + 1);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 2: amazon_10_scrolls waypoint & difficulty toggle loopback", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/original/amazon_10_scrolls.d2s",
    });
    assert.equal(loadRes.resp.ok, true, loadRes.resp.error?.message);
    assert.equal(loadRes.snap.charName, "TESTAMAZON");
    const prog = loadRes.resp.envelope.session.progression;
    const expectedWpCount = prog.waypoint_catalog.length;
    assert.equal(prog.is_expansion, true);
    assert.equal(expectedWpCount, 39);

    // Legit mode rejects unlocking all difficulties on a Normal Act 1 character
    const rejectedLegit = await driver.stepCommand({ kind: "ToggleAllDiffWaypoints" });
    assert.equal(rejectedLegit.resp.ok, false);
    assert.equal(rejectedLegit.snap.dirty, false);

    // Switch to Free mode to allow cross-difficulty/act waypoint unlocking
    await driver.stepCommand({ kind: "SelectWaypointMode", mode: "free" });
    const toggledAllWps = await driver.stepCommand({ kind: "ToggleAllDiffWaypoints" });
    assert.equal(toggledAllWps.snap.dirty, true);
    assert.equal(toggledAllWps.snap.hellWaypointCount, expectedWpCount);

    const { snap: reloadedSnap } = await driver.exportAndReload("scenario2-amazon-loopback.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.hellWaypointCount, expectedWpCount);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 3: focusedInput draft isolation, Rust boundary rejection, and persisted character edits", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const initialLevel = loadRes.snap.charLevel;
    const initialItems = loadRes.snap.itemCount;

    // 1. Keystroke draft edits stay strictly inside Elm (`NoOut`) until commit
    const focused = await driver.stepCommand({
      kind: "FocusField",
      key: "level",
      initial: String(initialLevel),
    });
    assert.equal(focused.emittedIntents.length, 0);
    assert.equal(focused.snap.focusedInputKey, "level");

    const typedInvalid = await driver.stepCommand({ kind: "EditFocusedInput", raw: "120" });
    assert.equal(typedInvalid.emittedIntents.length, 0);
    assert.equal(typedInvalid.snap.focusedInputRaw, "120");
    assert.equal(typedInvalid.snap.dirty, false);

    // 2. Commit out-of-range level (120) -> Rust rejects cleanly & keeps session clean
    const rejectedLevel = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.deepEqual(rejectedLevel.emittedIntents, [{ SetCharacterField: { field: "Level", value: 120 } }]);
    assert.equal(rejectedLevel.resp.ok, false);
    assert.equal(rejectedLevel.snap.rejectionCode, "invalid_character_mutation");
    assert.equal(rejectedLevel.snap.dirty, false);
    assert.equal(rejectedLevel.snap.charLevel, initialLevel);
    assert.equal(rejectedLevel.snap.focusedInputKey, null);
    await driver.stepCommand({ kind: "ClearBanner" });

    // 3. CancelFocusedInput discards draft without IPC
    await driver.stepCommand({ kind: "FocusField", key: "strength", initial: String(loadRes.snap.strengthBase) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: "999" });
    const canceled = await driver.stepCommand({ kind: "CancelFocusedInput" });
    assert.equal(canceled.emittedIntents.length, 0);
    assert.equal(canceled.snap.focusedInputKey, null);
    assert.equal(canceled.snap.dirty, false);

    // 4. Commit valid character profile edits (Free stat mode for arbitrary strength=200)
    await driver.stepCommand({ kind: "SelectStatMode", mode: "free" });
    for (const [key, raw] of [
      ["level", "50"],
      ["strength", "200"],
      ["gold_stash", "1234567"],
      ["char_name", "OrthoDruid"],
    ]) {
      await driver.stepCommand({ kind: "FocusField", key, initial: raw });
      await driver.stepCommand({ kind: "EditFocusedInput", raw });
      const committed = await driver.stepCommand({ kind: "CommitFocusedInput" });
      assert.equal(committed.resp.ok, true, `Commit failed for ${key}: ${committed.resp.error?.message}`);
      assert.equal(committed.snap.dirty, true);
    }

    // 5. Gold exceeding dynamic schema cap (level 50 * 10000 = 500000) is rejected by Rust
    await driver.stepCommand({ kind: "FocusField", key: "gold_character", initial: "600000" });
    const rejectedGold = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(rejectedGold.resp.ok, false);
    assert.equal(rejectedGold.snap.rejectionCode, "invalid_character_mutation");
    assert.equal(rejectedGold.snap.hasToast, true);
    assert.equal(rejectedGold.snap.toastRawCode, "invalid_character_mutation");

    // Dismiss the rejection toast (leaving valid edits intact)
    const dismissed = await driver.stepCommand({ kind: "DismissToast" });
    assert.equal(dismissed.snap.hasToast, false);

    // 6. Export checksum-valid .d2s and reload into fresh Rust session to verify true roundtrip fidelity
    const { snap: reloadedSnap } = await driver.exportAndReload("scenario3-character-loopback.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.charLevel, 50);
    assert.equal(reloadedSnap.strengthBase, 200);
    assert.equal(reloadedSnap.goldStash, 1234567);
    assert.equal(reloadedSnap.charName, "OrthoDruid");
    assert.equal(reloadedSnap.itemCount, initialItems);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 4: Item Studio property inspector & stat mutation engine", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    assert.equal(loadRes.snap.hasSession, true);

    // Switch to View A (Items workbench)
    await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });

    // 1. Select an item (Index 0: cm2 charm)
    const sel = await driver.stepCommand({ kind: "SelectItem", index: 0 });
    assert.equal(sel.snap.selectedItemIndex, 0);

    // 2a. Verify V3 backend rejects illegal Ethereal transition on charm cm2
    const ethReject = await driver.stepCommand({
      kind: "MutateItemBase",
      itemIndex: 0,
      defense: null,
      currentDurability: null,
      maxDurability: null,
      quantity: null,
      isEthereal: true,
    });
    assert.equal(ethReject.resp.ok, false);
    assert.equal(ethReject.snap.rejectionCode, "ethereal_transition");
    assert.equal(ethReject.snap.hasToast, true);
    await driver.stepCommand({ kind: "DismissToast" });

    // 2b. Toggle Ethereal on a durable non-ethereal non-Set non-Low armor/weapon
    const durableGear = loadRes.resp.envelope.session.items.find(
      (it) =>
        it.max_durability > 0 &&
        !it.is_ethereal &&
        it.quality !== "QualitySet" &&
        it.quality !== "QualityLow"
    );
    assert.ok(durableGear, "fixture must contain a durable non-ethereal gear item for V3 Ethereal toggle");
    const ethMutate = await driver.stepCommand({
      kind: "MutateItemBase",
      itemIndex: durableGear.index,
      defense: null,
      currentDurability: null,
      maxDurability: null,
      quantity: null,
      isEthereal: true,
    });
    assert.equal(ethMutate.resp.ok, true);
    assert.equal(ethMutate.snap.dirty, true);
    assert.equal(ethMutate.snap.canUndo, true);

    // 3. Strict affix range blocks +3 beyond affix max on Rust backend, then Free Range allows MutateItemProperty (+2 -> 5)
    const strictReject = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: {
        MutateItemProperty: {
          item_index: 0,
          stat_id: 2,
          delta: 3,
        },
      },
    });
    assert.equal(strictReject.resp.ok, false);
    await driver.stepCommand({ kind: "DismissToast" });

    const freeToggle = await driver.stepCommand({
      kind: "SetAffixRangeStrict",
      itemIndex: 0,
      statId: 2,
      param: 0,
      strict: false,
    });
    assert.equal(freeToggle.resp.ok, true);

    const propMutate = await driver.stepCommand({
      kind: "MutateItemProperty",
      itemIndex: 0,
      statId: 2,
      delta: 3,
    });
    assert.equal(propMutate.resp.ok, true);
    assert.equal(propMutate.snap.dirty, true);

    // 4. Test Undo functionality: Undo property mutation, then undo ethereal mutation
    const undoProp = await driver.stepCommand({ kind: "Undo" });
    assert.equal(undoProp.resp.ok, true);
    assert.equal(undoProp.snap.canRedo, true);

    const undoEth = await driver.stepCommand({ kind: "Undo" });
    assert.equal(undoEth.resp.ok, true);

    // 5. Redo back both mutations
    const redoEth = await driver.stepCommand({ kind: "Redo" });
    assert.equal(redoEth.resp.ok, true);

    const redoProp = await driver.stepCommand({ kind: "Redo" });
    assert.equal(redoProp.resp.ok, true);

    // 6. Attempt mutating a non-existent stat to verify ActionRejection
    const rejectMutate = await driver.stepCommand({
      kind: "MutateItemProperty",
      itemIndex: 0,
      statId: 9999,
      delta: 1,
    });
    assert.equal(rejectMutate.resp.ok, false);
    assert.equal(rejectMutate.snap.rejectionCode, "stat_not_found_on_item");
    assert.equal(rejectMutate.snap.hasToast, true);

    // 7. Dismiss rejection toast
    const dismissed = await driver.stepCommand({ kind: "DismissToast" });
    assert.equal(dismissed.snap.hasToast, false);

    // 8. Export checksum-valid .d2s and reload into fresh session to verify roundtrip
    const { snap: reloadedSnap } = await driver.exportAndReload("scenario4-item-mutation-loopback.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.charName, "TESTDRUID");
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 5: Mercenary Zone 4 item move, Act switch, Replaced Staging, and .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    assert.equal(loadRes.snap.mercAct, 3);
    assert.equal(loadRes.snap.mercPersistenceSupported, true);
    const helm = loadRes.resp.envelope.session.merc_items.find((it) => it.x === 1);
    assert.ok(helm, "Expected mercenary helm in slot 1");

    await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });

    // 1. Move merc helm to Stash (7, 7) and back to MercEquipment slot 1
    const moveOut = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: {
        MoveItem: {
          item_index: helm.index,
          target_container: "Stash",
          x: 7,
          y: 7,
        },
      },
    });
    assert.equal(moveOut.resp.ok, true);
    assert.equal(moveOut.resp.envelope.session.merc_items.length, 1);

    const moveBack = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: {
        MoveItem: {
          item_index: helm.index,
          target_container: "MercEquipment",
          x: 1,
          y: 0,
        },
      },
    });
    assert.equal(moveBack.resp.ok, true);
    assert.equal(moveBack.resp.envelope.session.merc_items.length, 2);

    // 2. Switch Act 3 -> Act 2 via Elm HeadlessHarness command; replaced staging guards export
    const switchAct2 = await driver.stepCommand({ kind: "SelectMercAct", actIndex: 2 });
    assert.equal(switchAct2.resp.ok, true);
    assert.equal(switchAct2.snap.mercAct, 2);
    assert.equal(switchAct2.snap.exportSupported, false);
    assert.equal(switchAct2.resp.envelope.session.merc_replaced_items.length, 2);

    // 2b. Pick up an item from MercReplaced and place it back down into MercReplaced
    const replacedItem = switchAct2.resp.envelope.session.merc_replaced_items[0];
    const pickReplaced = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: { SelectItemForMove: { item_index: replacedItem.index } },
    });
    assert.equal(pickReplaced.resp.ok, true);
    assert.ok(
      pickReplaced.resp.envelope.session.allowed_move_targets.some(
        (t) => t.container === "MercReplaced" && t.x === replacedItem.x && t.y === 0
      ),
      "MercReplaced slot should be in allowed_move_targets"
    );
    const dropReplaced = await driver.requestHost({
      cmd: "dispatch_intent",
      intent: {
        MoveItem: {
          item_index: replacedItem.index,
          target_container: "MercReplaced",
          x: replacedItem.x,
          y: 0,
        },
      },
    });
    assert.equal(dropReplaced.resp.ok, true);
    assert.equal(dropReplaced.resp.envelope.session.merc_replaced_items.length, 2);
    assert.equal(dropReplaced.resp.envelope.session.selected_move_item_index, null);

    // 3. Restore Replaced Mercenary swaps Act 3 and its 2 items back
    const restored = await driver.stepCommand({ kind: "RestoreReplacedMerc" });
    assert.equal(restored.resp.ok, true);
    assert.equal(restored.snap.mercAct, 3);
    assert.equal(restored.snap.exportSupported, true);
    assert.equal(restored.resp.envelope.session.merc_items.length, 2);

    // 4. Switch Act 3 -> Act 1, then Reclaim & Clear replaced staging
    const switchAct1 = await driver.stepCommand({ kind: "SelectMercAct", actIndex: 1 });
    assert.equal(switchAct1.resp.ok, true);
    assert.equal(switchAct1.snap.exportSupported, false);

    const cleared = await driver.stepCommand({ kind: "ClearReplacedMerc", reclaimToStorage: true });
    assert.equal(cleared.resp.ok, true);
    assert.equal(cleared.snap.exportSupported, true);
    assert.equal(cleared.snap.mercAct, 1);

    // 5. Export .d2s and reload into fresh session
    const { snap: reloadedSnap } = await driver.exportAndReload("scenario5-merc-roundtrip.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.mercAct, 1);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 6: Cycle 19 Hover keyboard shortcuts (Space/S/Escape), Duplicate, Delete, Undo, and .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const initialCount = loadRes.snap.itemCount;
    const invItem = loadRes.resp.envelope.session.items.find(
      (it) => it.container === "Inventory" && it.width === 1 && it.height === 1,
    );
    assert.ok(invItem, "Expected 1x1 inventory item");

    await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });

    // 1. Hover item and press Space to pick up, then Escape to cancel
    await driver.stepCommand({ kind: "HoverItem", index: invItem.index });
    const picked = await driver.stepCommand({
      kind: "KeyShortcut",
      key: " ",
      code: "Space",
      ctrlKey: false,
      altKey: false,
      metaKey: false,
      isInput: false,
    });
    assert.equal(picked.resp.ok, true);
    assert.equal(picked.resp.envelope.session.selected_move_item_index, invItem.index);

    const cancelled = await driver.stepCommand({
      kind: "KeyShortcut",
      key: "Escape",
      code: "Escape",
      ctrlKey: false,
      altKey: false,
      metaKey: false,
      isInput: false,
    });
    assert.equal(cancelled.resp.ok, true);
    assert.equal(cancelled.resp.envelope.session.selected_move_item_index, null);

    // 2. Press 's' while hovering to quick-move to Stash
    const quickStash = await driver.stepCommand({
      kind: "KeyShortcut",
      key: "s",
      code: "KeyS",
      ctrlKey: false,
      altKey: false,
      metaKey: false,
      isInput: false,
    });
    assert.equal(quickStash.resp.ok, true);
    assert.equal(quickStash.snap.dirty, true);
    const movedCard = quickStash.resp.envelope.session.items.find((it) => it.index === invItem.index);
    assert.equal(movedCard.container, "Stash");

    // 3. Duplicate item -> itemCount + 1
    const dup = await driver.stepCommand({ kind: "ContextDuplicateItem", itemIndex: invItem.index });
    assert.equal(dup.resp.ok, true);
    assert.equal(dup.snap.itemCount, initialCount + 1);
    const clonedIdx = dup.resp.envelope.session.items.at(-1).index;

    // 4. Delete cloned item -> itemCount back to initial, then Undo restores it
    const del = await driver.stepCommand({ kind: "ContextDeleteItem", itemIndex: clonedIdx });
    assert.equal(del.resp.ok, true);
    assert.equal(del.snap.itemCount, initialCount);

    const undone = await driver.stepCommand({ kind: "Undo" });
    assert.equal(undone.resp.ok, true);
    assert.equal(undone.snap.itemCount, initialCount + 1);

    // 5. Export .d2s and reload
    const { snap: reloadedSnap } = await driver.exportAndReload("scenario6-cycle19-roundtrip.d2s");
    assert.equal(reloadedSnap.dirty, false);
    assert.equal(reloadedSnap.itemCount, initialCount + 1);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 7 (Cycle 20): Item Option Editor Modal AddItemProperty / RemoveItemProperty / Undo / .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act3/TESTASSASSIN_Act3_ColdMercLvl21.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const session0 = loadRes.resp.envelope.session;
    assert.ok(session0.stat_catalog.length > 50, "stat_catalog should be populated from d2r-data");
    assert.equal(
      new Set(session0.stat_catalog.map((s) => s.stat_id)).size,
      session0.stat_catalog.length,
      "stat_catalog must not contain duplicate stat_id entries"
    );
    assert.equal(
      session0.stat_catalog.find((s) => s.name === "passive_mastery_gethit_rate")?.stat_id,
      212,
      "passive_mastery_gethit_rate must use stat_id 212"
    );
    assert.equal(
      session0.stat_catalog.find((s) => s.name === "passive_mastery_attack_speed")?.stat_id,
      213,
      "passive_mastery_attack_speed must use stat_id 213"
    );

    const targetItem = session0.items.find((it) => it.detailed_properties.length > 0);
    assert.ok(targetItem, "need a non-compact item");
    const chosenStat = session0.stat_catalog.find(
      (s) => s.param_bits === 0 && !targetItem.detailed_properties.some((p) => p.stat_id === s.stat_id) && s.max_value >= 15
    );
    assert.ok(chosenStat, "need an unused writable stat");
    const paramStat = session0.stat_catalog.find(
      (s) => s.param_bits >= 4 && !targetItem.detailed_properties.some((p) => p.stat_id === s.stat_id) && s.max_value >= 2 && s.min_value <= 2
    );
    assert.ok(paramStat, "need a parameterized stat in catalog");

    // 1. AddItemProperty via HeadlessHarness
    const addRes = await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: targetItem.index,
      statId: chosenStat.stat_id,
      value: 15,
    });
    assert.equal(addRes.resp.ok, true);
    assert.equal(addRes.snap.dirty, true);
    const updatedItem = addRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(updatedItem.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id && p.value === 15));

    // 2. RemoveItemProperty + Undo restores it
    const remRes = await driver.stepCommand({
      kind: "RemoveItemProperty",
      itemIndex: targetItem.index,
      statId: chosenStat.stat_id,
    });
    assert.equal(remRes.resp.ok, true);
    const removedItem = remRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(!removedItem.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id));

    const undoRes = await driver.stepCommand({ kind: "Undo" });
    assert.equal(undoRes.resp.ok, true);

    // 2b. Cycle 22 parameterized stat injection (param_bits > 0) + SetItemPropertyParam
    const addParamRes = await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: targetItem.index,
      statId: paramStat.stat_id,
      value: 2,
      param: 7,
    });
    assert.equal(addParamRes.resp.ok, true);

    const setParamRes = await driver.stepCommand({
      kind: "SetItemPropertyParam",
      itemIndex: targetItem.index,
      statId: paramStat.stat_id,
      param: 12,
    });
    assert.equal(setParamRes.resp.ok, true);

    // 3. Export .d2s and reload
    const { reloaded } = await driver.exportAndReload("scenario7-cycle20-roundtrip.d2s");
    const reloadedItem = reloaded.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(reloadedItem.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id && p.value === 15));
    assert.ok(reloadedItem.detailed_properties.some((p) => p.stat_id === paramStat.stat_id && p.value === 2 && p.param === 12));
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 8 (Cycle 21): View A Gold Stash/Inventory edit, negative gold rejection, and .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const session0 = loadRes.resp.envelope.session;
    assert.equal(session0.merc.persistence_supported, true);
    for (const item of [...session0.items, ...session0.merc_items]) {
      assert.ok(Array.isArray(item.socketed_items));
      assert.equal(item.socketed_items.length, item.socketed_names.length);
      assert.ok(item.socket_count >= item.socketed_items.length);
    }

    // 1. Negative gold triggers Rust ActionRejection without mutating state
    await driver.stepCommand({ kind: "FocusField", key: "gold_stash", initial: String(session0.stats.gold_stash) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: "-50" });
    const negRes = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(negRes.resp.ok, false);
    assert.equal(negRes.snap.rejectionCode, "invalid_character_mutation");

    // 2. Valid gold_stash + gold_character edits persist through .d2s export/reload
    await driver.stepCommand({ kind: "FocusField", key: "gold_stash", initial: String(session0.stats.gold_stash) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: "888888" });
    const stashRes = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(stashRes.resp.ok, true);

    await driver.stepCommand({ kind: "FocusField", key: "gold_character", initial: String(session0.stats.gold_inventory) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: "44444" });
    const invRes = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(invRes.resp.ok, true);

    const { reloaded } = await driver.exportAndReload("scenario8-cycle21-roundtrip.d2s");
    assert.equal(reloaded.envelope.session.stats.gold_stash, 888888);
    assert.equal(reloaded.envelope.session.stats.gold_inventory, 44444);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 9 (Cycle 23): Item Forge Draft staging, Discard isolation, Apply 1-step Undo/Redo, and .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const session0 = loadRes.resp.envelope.session;
    const targetItem = session0.items.find(
      (it) => !it.is_ear && !it.is_simple && it.detailed_properties.length > 0
    );
    assert.ok(targetItem, "Expected an editable non-simple item");

    const existingStatIds = new Set(targetItem.detailed_properties.map((p) => p.stat_id));
    const chosenStat = session0.stat_catalog.find(
      (s) => !existingStatIds.has(s.stat_id) && s.param_bits === 0 && s.min_value <= 15 && s.max_value >= 15
    );
    assert.ok(chosenStat, "Expected an unused 0-param stat in catalog");

    // 1. Open draft and add property -> staged in draft only, main item & undo_stack untouched
    const open1 = await driver.stepCommand({ kind: "OpenItemForgeDraft", itemIndex: targetItem.index });
    assert.equal(open1.resp.ok, true);
    assert.equal(open1.resp.envelope.session.active_item_draft.dirty, false);

    const add1 = await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: targetItem.index,
      statId: chosenStat.stat_id,
      value: 15,
      param: 0,
    });
    assert.equal(add1.resp.ok, true);
    assert.equal(add1.resp.envelope.session.active_item_draft.dirty, true);
    assert.ok(
      add1.resp.envelope.session.active_item_draft.card.detailed_properties.some(
        (p) => p.stat_id === chosenStat.stat_id && p.value === 15
      )
    );
    const mainDuringDraft = add1.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(!mainDuringDraft.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id));
    assert.equal(add1.resp.envelope.session.can_undo, false);

    // 2. Discard draft -> clears draft, main item & undo_stack remain untouched
    const discardRes = await driver.stepCommand({ kind: "DiscardItemForgeDraft" });
    assert.equal(discardRes.resp.ok, true);
    assert.equal(discardRes.resp.envelope.session.active_item_draft, null);
    assert.equal(discardRes.resp.envelope.session.can_undo, false);
    const mainAfterDiscard = discardRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(!mainAfterDiscard.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id));

    // 3. Re-open draft, add property, Apply -> commits atomically in 1 undo step
    await driver.stepCommand({ kind: "OpenItemForgeDraft", itemIndex: targetItem.index });
    await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: targetItem.index,
      statId: chosenStat.stat_id,
      value: 15,
      param: 0,
    });
    const applyRes = await driver.stepCommand({ kind: "ApplyItemForgeDraft" });
    assert.equal(applyRes.resp.ok, true);
    assert.equal(applyRes.resp.envelope.session.active_item_draft, null);
    assert.equal(applyRes.resp.envelope.session.can_undo, true);
    const mainAfterApply = applyRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(mainAfterApply.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id && p.value === 15));

    // 4. Single Undo reverts, single Redo restores
    const undoRes = await driver.stepCommand({ kind: "Undo" });
    assert.equal(undoRes.resp.ok, true);
    assert.equal(undoRes.resp.envelope.session.can_undo, false);
    assert.equal(undoRes.resp.envelope.session.can_redo, true);
    const mainAfterUndo = undoRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(!mainAfterUndo.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id));

    const redoRes = await driver.stepCommand({ kind: "Redo" });
    assert.equal(redoRes.resp.ok, true);
    const mainAfterRedo = redoRes.resp.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(mainAfterRedo.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id && p.value === 15));

    // 5. Export .d2s and reload
    const { reloaded } = await driver.exportAndReload("scenario9-cycle23-roundtrip.d2s");
    const reloadedItem = reloaded.envelope.session.items.find((it) => it.index === targetItem.index);
    assert.ok(reloadedItem.detailed_properties.some((p) => p.stat_id === chosenStat.stat_id && p.value === 15));
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 10 (Cycle 25): StatMode Legit/Free, ResetStats, SyncStatPointsToRules, Vitals breakdown, and .d2s roundtrip", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    const s0 = loadRes.resp.envelope.session;
    assert.equal(s0.stat_mode, "Legit");
    assert.ok(s0.stats.life <= s0.stats.max_life);
    assert.ok(s0.stats.mana <= s0.stats.max_mana);
    assert.ok(s0.stats.stamina <= s0.stats.max_stamina);
    assert.equal(s0.stats.max_life, s0.stats.life_pure + s0.stats.life_bonus);

    // 1. SyncStatPointsToRules aligns unspent points to rule_cap - invested
    const syncRes = await driver.stepCommand({ kind: "SyncStatPointsToRules" });
    assert.equal(syncRes.resp.ok, true);
    const s1 = syncRes.resp.envelope.session;
    const expectedUnspent = Math.max(0, s1.stats.stat_points_rule_cap - s1.stats.stat_points_invested);
    assert.equal(s1.stats.unspent_stat_points, expectedUnspent);

    // 2. Legit mode debits unspent on increase and blocks over-allocation
    const curStr = s1.stats.strength_base;
    await driver.stepCommand({ kind: "FocusField", key: "strength", initial: String(curStr) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: String(curStr + 10) });
    const incRes = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(incRes.resp.ok, true);
    assert.equal(incRes.resp.envelope.session.stats.strength_base, curStr + 10);
    assert.equal(incRes.resp.envelope.session.stats.unspent_stat_points, expectedUnspent - 10);

    await driver.stepCommand({ kind: "FocusField", key: "strength", initial: String(curStr + 10) });
    await driver.stepCommand({ kind: "EditFocusedInput", raw: String(curStr + 10 + expectedUnspent) });
    const overRes = await driver.stepCommand({ kind: "CommitFocusedInput" });
    assert.equal(overRes.resp.ok, false);

    // 3. ResetStats restores class base stats and refunds invested points, persisted across .d2s roundtrip
    const resetRes = await driver.stepCommand({ kind: "ResetStats" });
    assert.equal(resetRes.resp.ok, true);
    assert.equal(resetRes.resp.envelope.session.stats.strength_base, resetRes.resp.envelope.session.schema.class_base_str);
    assert.equal(resetRes.resp.envelope.session.stats.stat_points_invested, 0);

    const { reloaded } = await driver.exportAndReload("scenario10-cycle25-roundtrip.d2s");
    assert.equal(reloaded.envelope.session.stats.strength_base, reloaded.envelope.session.schema.class_base_str);
  } finally {
    await driver.close();
  }
});

test("Closed-loop scenario 11: Source-free V3 manufacturing, backend rejections, and V3 item editor symmetry", async () => {
  const driver = createClosedLoopDriver();
  try {
    const loadRes = await driver.requestHost({
      cmd: "load_fixture_path",
      path: "tests/fixtures/savegames/gameplay/normal/act5/TESTDRUID_Quest3_AnyaRescued.d2s",
    });
    assert.equal(loadRes.resp.ok, true);
    await driver.stepCommand({ kind: "SwitchView", view: "ViewA" });

    const moveToStashIfTemp = async (respEnvelope, itemIndex) => {
      const card = respEnvelope.session.items
        .concat(respEnvelope.session.temp_items || [])
        .find((it) => it.index === itemIndex);
      if (card && card.container === "TempInventory") {
        await driver.stepCommand({ kind: "HoverItem", index: itemIndex });
        const moved = await driver.stepCommand({
          kind: "KeyShortcut",
          key: "s",
          code: "KeyS",
          ctrlKey: false,
          altKey: false,
          metaKey: false,
          isInput: false,
        });
        assert.equal(moved.resp.ok, true);
        return moved.resp.envelope;
      }
      return respEnvelope;
    };

    // 1. SpawnShopItem + ManufactureItem across key quality families
    const pbRes = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "7cr", kind: "ManufactureNormal", roll: "RollMaximum" },
      targetContainer: "SpawnAuto",
    });
    assert.equal(pbRes.resp.ok, true);
    let lastEnv = pbRes.resp.envelope;
    const pbCard = lastEnv.session.items.at(-1);
    assert.equal(pbCard.code, "7cr");
    assert.equal(pbCard.current_durability, null);
    assert.equal(pbCard.max_durability, 0);
    lastEnv = await moveToStashIfTemp(lastEnv, pbCard.index);

    const ethXrsRes = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "xrs", kind: "ManufactureEthereal", ethereal: true },
      targetContainer: "SpawnAuto",
    });
    assert.equal(ethXrsRes.resp.ok, true);
    const xrsIdx = ethXrsRes.resp.envelope.session.items.at(-1).index;
    assert.equal(ethXrsRes.resp.envelope.session.items.at(-1).is_ethereal, true);
    lastEnv = await moveToStashIfTemp(ethXrsRes.resp.envelope, xrsIdx);

    const rwRes = await driver.stepCommand({ kind: "SpawnShopItem", catalogId: "rw:146:xrs" });
    assert.equal(rwRes.resp.ok, true);
    const rwCard = rwRes.resp.envelope.session.items.at(-1);
    assert.equal(rwCard.quality, "QualityRuneword");
    lastEnv = await moveToStashIfTemp(rwRes.resp.envelope, rwCard.index);

    const uniqRes = await driver.stepCommand({ kind: "SpawnShopItem", catalogId: "uniq:129" });
    assert.equal(uniqRes.resp.ok, true);
    const uniqCard = uniqRes.resp.envelope.session.items.at(-1);
    assert.equal(uniqCard.quality, "QualityUnique");
    lastEnv = await moveToStashIfTemp(uniqRes.resp.envelope, uniqCard.index);

    const craftRes = await driver.stepCommand({ kind: "SpawnShopItem", catalogId: "craft:64:fhl" });
    assert.equal(craftRes.resp.ok, true);
    const craftCard = craftRes.resp.envelope.session.items.at(-1);
    assert.equal(craftCard.quality, "QualityCrafted");
    lastEnv = await moveToStashIfTemp(craftRes.resp.envelope, craftCard.index);

    // 2. Non-ethereal stackable jav & explicit backend rejections preserved verbatim
    const nonEthStackRes = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "jav", kind: "ManufactureNormal", quantity: 5 },
      targetContainer: "SpawnAuto",
    });
    assert.equal(nonEthStackRes.resp.ok, true);
    const nonEthJavCard = nonEthStackRes.resp.envelope.session.items.at(-1);
    assert.equal(nonEthJavCard.code, "jav");
    assert.equal(nonEthJavCard.is_ethereal, false);
    assert.equal(nonEthJavCard.quantity, 5);
    lastEnv = await moveToStashIfTemp(nonEthStackRes.resp.envelope, nonEthJavCard.index);

    const unmappedRwReject = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "xrs", kind: { ManufactureRuneword: { runewordId: 9999 } } },
    });
    assert.equal(unmappedRwReject.resp.ok, false);
    assert.ok(unmappedRwReject.snap.rejectionCode.length > 0);
    await driver.stepCommand({ kind: "DismissToast" });

    const unsupportedUniqReject = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "", kind: { ManufactureUnique: { uniqueId: 22 } } },
    });
    assert.equal(unsupportedUniqReject.resp.ok, false);
    assert.ok(unsupportedUniqReject.snap.rejectionCode.length > 0);
    await driver.stepCommand({ kind: "DismissToast" });

    const ethSupReject = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "xrs", kind: { ManufactureSuperior: { subtype: 2 } }, ethereal: true },
    });
    assert.equal(ethSupReject.resp.ok, false);
    assert.equal(ethSupReject.snap.rejectionCode, "ethereal_quality_unsupported");
    await driver.stepCommand({ kind: "DismissToast" });

    // 3. Cycle 12 stored SetItemIdentified + unidentified property-edit guard
    const unidentRes = await driver.stepCommand({
      kind: "SetItemIdentified",
      itemIndex: xrsIdx,
      isIdentified: false,
    });
    assert.equal(unidentRes.resp.ok, true);
    assert.equal(
      unidentRes.resp.envelope.session.items.find((it) => it.index === xrsIdx).is_identified,
      false
    );

    const blockedAdd = await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: xrsIdx,
      statId: 0,
      value: 10,
      param: 0,
    });
    assert.equal(blockedAdd.resp.ok, false);
    assert.equal(blockedAdd.snap.rejectionCode, "unidentified_v3_item_immutable");
    await driver.stepCommand({ kind: "DismissToast" });

    const reidentRes = await driver.stepCommand({
      kind: "SetItemIdentified",
      itemIndex: xrsIdx,
      isIdentified: true,
    });
    assert.equal(reidentRes.resp.ok, true);

    const allowedAdd = await driver.stepCommand({
      kind: "AddItemProperty",
      itemIndex: xrsIdx,
      statId: 0,
      value: 10,
      param: 0,
    });
    assert.equal(allowedAdd.resp.ok, true);

    // 4. SetItemSockets, InsertSocketedRune, ClearSocketedItems
    const sockRes = await driver.stepCommand({
      kind: "SetItemSockets",
      itemIndex: xrsIdx,
      sockets: 3,
    });
    assert.equal(sockRes.resp.ok, true);

    const insertRes = await driver.stepCommand({
      kind: "InsertSocketedRune",
      itemIndex: xrsIdx,
      runeCode: "r08",
    });
    assert.equal(insertRes.resp.ok, true);
    assert.equal(
      insertRes.resp.envelope.session.items.find((it) => it.index === xrsIdx).socketed_items.length,
      1
    );

    const clearRes = await driver.stepCommand({
      kind: "ClearSocketedItems",
      itemIndex: xrsIdx,
    });
    assert.equal(clearRes.resp.ok, true);
    assert.equal(
      clearRes.resp.envelope.session.items.find((it) => it.index === xrsIdx).socketed_items.length,
      0
    );

    const reinsertRes = await driver.stepCommand({
      kind: "InsertSocketedRune",
      itemIndex: xrsIdx,
      runeCode: "r08",
    });
    assert.equal(reinsertRes.resp.ok, true);

    // 5. Staffmod SetItemSingleSkillBonus
    const wndRes = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: {
        code: "wnd",
        kind: "ManufactureNormal",
        staffmods: [{ skillId: 66, bonus: 2 }],
      },
    });
    assert.equal(wndRes.resp.ok, true);
    const wndIdx = wndRes.resp.envelope.session.items.at(-1).index;
    lastEnv = await moveToStashIfTemp(wndRes.resp.envelope, wndIdx);

    const skillRes = await driver.stepCommand({
      kind: "SetItemSingleSkillBonus",
      itemIndex: wndIdx,
      skillId: 66,
      bonus: 3,
    });
    assert.equal(skillRes.resp.ok, true);
    const wndAfter = skillRes.resp.envelope.session.items.find((it) => it.index === wndIdx);
    assert.ok(wndAfter.detailed_properties.some((p) => p.stat_id === 107 && p.param === 66 && p.value === 3));

    // 6. Charged skill SetItemSkillCharges (Nord's Tenderizer #384)
    const nordsRes = await driver.stepCommand({
      kind: "ManufactureItem",
      spec: { code: "7cl", kind: { ManufactureUnique: { uniqueId: 384 } }, roll: "RollMaximum" },
    });
    assert.equal(nordsRes.resp.ok, true);
    const nordsCard = nordsRes.resp.envelope.session.items.at(-1);
    const chargeProp = nordsCard.detailed_properties.find((p) => p.stat_id === 204);
    assert.ok(chargeProp, "Nord's Tenderizer must project stat 204 charge metadata");
    lastEnv = await moveToStashIfTemp(nordsRes.resp.envelope, nordsCard.index);

    const targetCur = Math.max(0, chargeProp.charge_max - 3);
    const chargeRes = await driver.stepCommand({
      kind: "SetItemSkillCharges",
      itemIndex: nordsCard.index,
      skillId: chargeProp.charge_skill_id,
      level: chargeProp.charge_level,
      current: targetCur,
    });
    assert.equal(chargeRes.resp.ok, true);
    const nordsUpdated = chargeRes.resp.envelope.session.items.find((it) => it.index === nordsCard.index);
    const updatedCharge = nordsUpdated.detailed_properties.find((p) => p.stat_id === 204);
    assert.equal(updatedCharge.charge_current, targetCur);

    // 7. Export .d2s and reload
    const { reloaded } = await driver.exportAndReload("scenario11-v3-manufacture-roundtrip.d2s");
    const reloadedXrs = reloaded.envelope.session.items.find(
      (it) =>
        it.code === "xrs" &&
        it.is_ethereal &&
        it.quality === "QualityNormal" &&
        it.detailed_properties.some((p) => p.stat_id === 0 && p.value === 10)
    );
    const reloadedWnd = reloaded.envelope.session.items.find(
      (it) =>
        it.code === "wnd" &&
        it.detailed_properties.some((p) => p.stat_id === 107 && p.param === 66 && p.value === 3)
    );
    const reloadedNords = reloaded.envelope.session.items.find(
      (it) => it.code === "7cl" && it.quality === "QualityUnique"
    );
    assert.ok(reloadedXrs, "reloaded Ethereal Cuirass must survive roundtrip");
    assert.equal(reloadedXrs.socket_count, 3);
    assert.equal(reloadedXrs.socketed_items.length, 1);
    assert.ok(reloadedWnd, "reloaded Wand with staffmod skill bonus 3 must survive roundtrip");
    assert.ok(reloadedNords, "reloaded Nord's Tenderizer must survive roundtrip");
    assert.equal(reloadedNords.detailed_properties.find((p) => p.stat_id === 204).charge_current, targetCur);
  } finally {
    await driver.close();
  }
});
