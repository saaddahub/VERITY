import { test } from "node:test";
import assert from "node:assert/strict";
import type { SecurityStatus } from "./api.ts";
import { ago, elapsed, otherProduct, protector } from "./security.ts";

const status = (products: SecurityStatus["products"]): SecurityStatus => ({ products, can_scan: false, defender: null });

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
