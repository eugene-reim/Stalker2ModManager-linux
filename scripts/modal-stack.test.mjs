import { test } from "node:test";
import assert from "node:assert/strict";
import { isTopModal, popModal, pushModal, registerModal } from "../src/components/modal-stack.mjs";

test("stacked modals keep only the topmost modal active for Escape", () => {
  const closeLaunch = registerModal("launch");
  assert.equal(isTopModal("launch"), true);

  const closeConfirm = registerModal("confirm");
  assert.equal(isTopModal("confirm"), true);
  assert.equal(isTopModal("launch"), false, "underlying dialog must ignore Escape");

  closeConfirm();
  assert.equal(isTopModal("confirm"), false);
  assert.equal(isTopModal("launch"), true, "closing confirmation restores the dialog");

  closeLaunch();
  assert.equal(isTopModal("launch"), false);
  assert.equal(isTopModal("confirm"), false);
});

test("duplicate registrations and out-of-order pops keep the stack consistent", () => {
  const first = registerModal("dialog");
  const second = registerModal("dialog");
  assert.equal(isTopModal("dialog"), true);
  first();
  assert.equal(isTopModal("dialog"), true, "older cleanup must not remove the current registration");
  second();
  assert.equal(isTopModal("dialog"), false);

  pushModal("under");
  pushModal("top");
  popModal("under");
  assert.equal(isTopModal("top"), true, "removing an underlying modal must not change the top");
  popModal("top");
  assert.equal(isTopModal("top"), false);
});
