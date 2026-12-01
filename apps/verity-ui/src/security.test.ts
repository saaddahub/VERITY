import { test } from "node:test";
import assert from "node:assert/strict";
import type { SecurityStatus } from "./api.ts";
import { ago, baseName, customScan, elapsed, otherProduct, playedOn, protector } from "./security.ts";

const status = (products: SecurityStatus["products"]): SecurityStatus => ({
  products,
  can_scan: false,
  defender: null,
  game_scans: [],
});

test("ages read in plain words", () => {
  assert.equal(ago(null), "never");
  assert.equal(ago(0), "today");
  assert.equal(ago(1), "yesterday");
  assert.equal(ago(41), "41 days ago");
  assert.equal(elapsed(null), "");
  assert.equal(elapsed(20), "under a minute");
  assert.equal(elapsed(312), "5 min");
  assert.equal(elapsed(4320), "1 h 12 min");
});

test("names the product that is on, and whether it is not Defender", () => {
  const bitdefender = status([
    { name: "Microsoft Defender Antivirus", state: "off", up_to_date: true },
    { name: "Bitdefender Antivirus", state: "on", up_to_date: true },
  ]);
  assert.equal(protector(bitdefender)?.name, "Bitdefender Antivirus");
  assert.equal(otherProduct(bitdefender)?.name, "Bitdefender Antivirus");

  const defender = status([{ name: "Microsoft Defender Antivirus", state: "on", up_to_date: true }]);
  assert.equal(otherProduct(defender), null);

  const none = status([{ name: "Microsoft Defender Antivirus", state: "snoozed", up_to_date: false }]);
  assert.equal(protector(none), null);
  assert.equal(otherProduct(none), null);
});

test("custom scans show only the picked name and Defender's outcome", () => {
  assert.equal(baseName("D:\\Downloads\\setup.exe"), "setup.exe");
  assert.equal(baseName("E:\\"), "E:");
  assert.equal(baseName("C:\\Users\\you\\Music\\"), "Music");

  assert.equal(customScan("setup.exe").state, "running");
  const threat = { name: "Virus:DOS/EICAR_Test_File", severity: "Severe", status: "Quarantined" };
  const found = customScan("setup.exe", { result: 0, threats: [threat], elapsed_s: 4 });
  assert.equal(found.state, "done");
  assert.equal(found.kind, "custom");
  assert.deepEqual(found.threats, [threat]);
  assert.equal(customScan("x", { result: 2147749889, threats: [], elapsed_s: 0 }).state, "failed");
  const err = customScan("x", { error: "Scans wait until your game session ends" });
  assert.equal(err.state, "failed");
  assert.equal(err.error, "Scans wait until your game session ends");
});

test("names the game a scan interrupted", () => {
  const s = { session_id: 4, started_utc: "2026-11-28T12:00:00Z", game: "Forza Horizon 5" };
  assert.equal(playedOn(s, "en-GB"), "Forza Horizon 5 on 28 Nov");
  assert.equal(playedOn({ ...s, game: null }, "en-GB"), "a game on 28 Nov");
});
