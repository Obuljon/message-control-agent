import { useCallback, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../lib/i18n";
import { HOVER_DELAY_MS, placeInfoTip, type InfoTipPlacement } from "../lib/infoTip";

/**
 * A round "i" button next to a setting. A click (or Enter/Space) shows the
 * explanation at once; resting the pointer on it shows it after two seconds.
 * Escape, a click elsewhere, scrolling or resizing closes it.
 */
export function InfoTip({ text }: { text: string }) {
  const { t } = useI18n();
  const id = useId();
  const button = useRef<HTMLButtonElement>(null);
  const tip = useRef<HTMLSpanElement>(null);
  const timer = useRef<number | undefined>(undefined);
  const openedByHover = useRef(false);
  const [placement, setPlacement] = useState<InfoTipPlacement | null>(null);
  const [themeClass, setThemeClass] = useState("");

  const clearTimer = useCallback(() => {
    if (timer.current !== undefined) window.clearTimeout(timer.current);
    timer.current = undefined;
  }, []);
  const show = (byHover: boolean) => {
    const element = button.current;
    if (!element) return;
    openedByHover.current = byHover;
    const shell = element.closest(".app-shell");
    setThemeClass(shell ? [...shell.classList].find((name) => name.startsWith("theme-")) ?? "" : "");
    setPlacement(placeInfoTip(element.getBoundingClientRect(), window.innerWidth, window.innerHeight));
  };
  const hide = useCallback(() => {
    clearTimer();
    setPlacement(null);
  }, [clearTimer]);

  useEffect(() => clearTimer, [clearTimer]);
  useEffect(() => {
    if (!placement) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") hide();
    };
    const onPointer = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!button.current?.contains(target) && !tip.current?.contains(target)) hide();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("scroll", hide, true);
    window.addEventListener("resize", hide);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("scroll", hide, true);
      window.removeEventListener("resize", hide);
    };
  }, [placement, hide]);

  return (
    <>
      <button
        ref={button}
        type="button"
        className={`info-tip-button${placement ? " is-open" : ""}`}
        aria-label={t("More information")}
        aria-expanded={placement !== null}
        aria-describedby={placement ? id : undefined}
        onClick={(event) => {
          // Inside a <label>: do not toggle or focus the setting itself.
          event.preventDefault();
          event.stopPropagation();
          clearTimer();
          if (placement && !openedByHover.current) hide();
          else show(false);
        }}
        onMouseEnter={() => {
          clearTimer();
          if (!placement) timer.current = window.setTimeout(() => show(true), HOVER_DELAY_MS);
        }}
        onMouseLeave={() => {
          clearTimer();
          if (openedByHover.current) hide();
        }}
      >
        i
      </button>
      {placement &&
        createPortal(
          <span
            ref={tip}
            id={id}
            role="tooltip"
            className={`info-tip ${themeClass}`}
            style={{
              left: placement.left,
              top: placement.top,
              bottom: placement.bottom,
              maxWidth: placement.width,
            }}
          >
            {text}
          </span>,
          document.body,
        )}
    </>
  );
}
