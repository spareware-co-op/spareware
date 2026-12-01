// What the page says of what the server left out of a drawing. No imports: it is plain text from the
// server's `skipped` list, so Node can test it (server/tests/browser/check_skipped_words.mjs).

/**
 * What the server left out of a drawing, in words: the elements it could not draw, and the hatches
 * it left out as too dense at this scale (their regions are still outlined), each material once with
 * its count of regions. An entry with no `kind` is an element not drawn.
 */
export function skippedWords(skipped) {
  const parts = [];
  const elements = skipped.filter((s) => s.kind !== 'hatch').map((s) => s.element);
  if (elements.length) parts.push(`Not drawn: ${elements.join(', ')}.`);
  const hatches = skipped
    .filter((s) => s.kind === 'hatch')
    .map((s) => `${s.element} (${s.regions} ${s.regions === 1 ? 'region' : 'regions'})`);
  if (hatches.length) parts.push(`Hatch left out, too dense at this scale: ${hatches.join(', ')}.`);
  return parts.join(' ');
}
