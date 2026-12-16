// Fitting browser text into the schema's string bounds. The schema counts
// Unicode code points, as the Rust codec and the generated validators do, so
// text is cut by code points, never inside a surrogate pair.

/** How many code points the text holds, as the schema counts its length. */
export function codePointCount(text: string): number {
  return Array.from(text).length;
}

/** The text, cut to at most `maximumCodePoints` code points. */
export function truncateToCodePoints(text: string, maximumCodePoints: number): string {
  let kept = 0;
  let endIndex = 0;
  for (const codePoint of text) {
    if (kept === maximumCodePoints) {
      return text.slice(0, endIndex);
    }
    kept += 1;
    endIndex += codePoint.length;
  }
  return text;
}

/**
 * Browser text as the protocol may carry it: well formed, each lone
 * surrogate replaced by U+FFFD, since a page can put one in its title and
 * the Rust codec refuses the JSON escape it would become, and then cut to
 * its bound.
 */
export function protocolText(text: string, maximumCodePoints: number): string {
  return truncateToCodePoints(text.toWellFormed(), maximumCodePoints);
}
