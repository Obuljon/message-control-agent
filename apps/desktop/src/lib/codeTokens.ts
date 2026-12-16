/**
 * Splits user-visible text into plain and technical segments so error codes
 * (TELEGRAM_CLIENT_NOT_REGISTERED) and TDLib/runtime state identifiers
 * (wait_tdlib_parameters, authorizationStateWaitCode) can be rendered in the
 * monospace face. Pure; rendering happens in the component.
 */
export type TextSegment = { text: string; code: boolean };

// UPPER_SNAKE codes with at least one underscore, snake_case identifiers with
// at least one underscore, and TDLib camelCase type names.
const TECHNICAL =
  /\b(?:[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+|[a-z][a-z0-9]*(?:_[a-z0-9]+)+|(?:authorizationState|update|chatType)[A-Z][A-Za-z]+)\b/g;

export function codeSegments(text: string): TextSegment[] {
  const segments: TextSegment[] = [];
  let last = 0;
  for (const match of text.matchAll(TECHNICAL)) {
    const start = match.index ?? 0;
    if (start > last) segments.push({ text: text.slice(last, start), code: false });
    segments.push({ text: match[0], code: true });
    last = start + match[0].length;
  }
  if (last < text.length) segments.push({ text: text.slice(last), code: false });
  return segments;
}
