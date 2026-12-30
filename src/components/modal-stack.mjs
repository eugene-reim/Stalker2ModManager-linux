/**
 * Stack of mounted Modal instances. Escape closes only the topmost modal so a
 * stacked confirmation cannot also dismiss the dialog underneath it. Plain ESM
 * so node:test can import it directly; TypeScript declarations live in
 * modal-stack.d.mts.
 */

const stack = [];

export function pushModal(id) {
  stack.push(id);
}

export function popModal(id) {
  const index = stack.lastIndexOf(id);
  if (index !== -1) stack.splice(index, 1);
}

export function registerModal(id) {
  pushModal(id);
  return () => popModal(id);
}

export function isTopModal(id) {
  return stack.length > 0 && stack[stack.length - 1] === id;
}
