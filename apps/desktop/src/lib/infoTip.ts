/** How long the pointer must rest on the "i" before the explanation shows. */
export const HOVER_DELAY_MS = 2_000;

const TIP_WIDTH = 300;
const MARGIN = 8;
const GAP = 8;
/** Below the button unless less than this much room is left there. */
const ROOM_BELOW = 160;

export type InfoTipPlacement = {
  left: number;
  width: number;
  top?: number;
  bottom?: number;
};

/**
 * Where to show an explanation for a button at `rect`, in viewport pixels:
 * centred under the button (above it near the bottom edge), kept inside the
 * window with a small margin.
 */
export function placeInfoTip(
  rect: { left: number; top: number; bottom: number; width: number },
  viewportWidth: number,
  viewportHeight: number,
): InfoTipPlacement {
  const width = Math.max(120, Math.min(TIP_WIDTH, viewportWidth - 2 * MARGIN));
  const centre = rect.left + rect.width / 2;
  const left = Math.min(Math.max(centre - width / 2, MARGIN), viewportWidth - width - MARGIN);
  if (viewportHeight - rect.bottom >= ROOM_BELOW) {
    return { left: Math.max(left, MARGIN), width, top: rect.bottom + GAP };
  }
  return { left: Math.max(left, MARGIN), width, bottom: viewportHeight - rect.top + GAP };
}
