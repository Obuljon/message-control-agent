import { describe, expect, it } from "vitest";
import type { TelegramClientMessage, TelegramMedia } from "./runtime";
import {
  fitWithin,
  formatBytes,
  formatDuration,
  mediaBlobType,
  mediaPresentation,
  minithumbnailSrc,
  playbackProgress,
  waveformBars,
} from "./telegramMedia";

const media = (overrides: Partial<TelegramMedia> = {}): TelegramMedia => ({
  file: { file_id: 21, size_bytes: 12_345 },
  width: null,
  height: null,
  duration_seconds: null,
  mime_type: null,
  title: null,
  performer: null,
  minithumbnail: null,
  waveform: null,
  has_caption: false,
  ...overrides,
});

const message = (
  kind: TelegramClientMessage["kind"],
  overrides: Partial<TelegramClientMessage> = {},
): TelegramClientMessage => ({
  message_id: "1",
  chat_id: "42",
  sender_id: "9",
  text: "[Synthetic]",
  timestamp_ms: 1_700_000_000_000,
  outgoing: false,
  kind,
  media_name: null,
  media: media(),
  reply_to_message_id: null,
  ...overrides,
});

describe("mediaPresentation", () => {
  it("keeps text, unsupported and metadata-less messages as plain text", () => {
    expect(mediaPresentation(message("text"))).toEqual({ type: "none" });
    expect(mediaPresentation(message("unsupported"))).toEqual({ type: "none" });
    expect(mediaPresentation(message("photo", { media: null }))).toEqual({ type: "none" });
    expect(mediaPresentation(message("photo", { media: undefined }))).toEqual({ type: "none" });
  });

  it("renders photos and voice/audio, hiding placeholder text unless captioned", () => {
    expect(mediaPresentation(message("photo"))).toMatchObject({ type: "photo", showText: false });
    expect(
      mediaPresentation(message("voice", { media: media({ has_caption: true }) })),
    ).toMatchObject({ type: "audio", voice: true, showText: true });
    expect(mediaPresentation(message("audio"))).toMatchObject({ type: "audio", voice: false });
  });

  it("labels out-of-scope kinds with duration and size", () => {
    expect(
      mediaPresentation(message("video", { media: media({ duration_seconds: 75 }) })),
    ).toEqual({ type: "placeholder", label: "Video · 1:15 · 12 KB", showText: false });
    expect(
      mediaPresentation(message("sticker", { media_name: "Sticker 🙂", media: media({ file: null }) })),
    ).toEqual({ type: "placeholder", label: "Sticker 🙂", showText: false });
  });
});

describe("formatting", () => {
  it("formats durations and sizes", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(7)).toBe("0:07");
    expect(formatDuration(3_725)).toBe("1:02:05");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(12_345)).toBe("12 KB");
    expect(formatBytes(4_000_000)).toBe("3.8 MB");
  });

  it("fits photos inside the bubble box without upscaling", () => {
    expect(fitWithin(1280, 960)).toEqual({ width: 280, height: 210 });
    expect(fitWithin(600, 1200)).toEqual({ width: 160, height: 320 });
    expect(fitWithin(100, 50)).toEqual({ width: 100, height: 50 });
    expect(fitWithin(null, null)).toEqual({ width: 280, height: 210 });
  });
});

describe("minithumbnailSrc", () => {
  it("builds a JPEG data URL only from plain base64", () => {
    const thumb = (jpeg_base64: string) =>
      media({ minithumbnail: { width: 40, height: 30, jpeg_base64 } });
    expect(minithumbnailSrc(thumb("/9j/4AAQ"))).toBe("data:image/jpeg;base64,/9j/4AAQ");
    expect(minithumbnailSrc(thumb('x" onerror="'))).toBeNull();
    expect(minithumbnailSrc(thumb("abc"))).toBeNull();
    expect(minithumbnailSrc(media())).toBeNull();
  });
});

describe("waveformBars", () => {
  it("resamples to the bar count with clamped peaks", () => {
    expect(waveformBars(null)).toEqual([]);
    expect(waveformBars([31, 0, 0, 0], 2)).toEqual([1, 0.1]);
    const bars = waveformBars([40, -3, 15], 3);
    expect(bars).toEqual([1, 0.1, 15 / 31]);
    expect(waveformBars(Array(100).fill(31), 40)).toHaveLength(40);
  });
});

describe("documents", () => {
  it("presents downloadable documents with their name", () => {
    expect(mediaPresentation(message("document", { media_name: "report.pdf" }))).toMatchObject({
      type: "document",
      name: "report.pdf",
    });
    expect(mediaPresentation(message("document"))).toMatchObject({ type: "document", name: "Document" });
    expect(mediaPresentation(message("document", { media: media({ file: null }) }))).toMatchObject({
      type: "placeholder",
    });
  });
});

describe("mediaBlobType", () => {
  it("keeps declared audio types and falls back safely", () => {
    expect(mediaBlobType("photo", "text/html")).toBe("image/jpeg");
    expect(mediaBlobType("voice", "audio/ogg")).toBe("audio/ogg");
    expect(mediaBlobType("audio", "AUDIO/MPEG")).toBe("audio/mpeg");
    expect(mediaBlobType("voice", "text/html")).toBe("audio/ogg");
    expect(mediaBlobType("audio", null)).toBe("audio/mpeg");
    expect(mediaBlobType("audio", "audio/<script>")).toBe("audio/mpeg");
  });
});

describe("playbackProgress", () => {
  it("is bounded and tolerates unknown durations", () => {
    expect(playbackProgress(5, 10)).toBe(0.5);
    expect(playbackProgress(20, 10)).toBe(1);
    expect(playbackProgress(5, 0)).toBe(0);
    expect(playbackProgress(5, Number.NaN)).toBe(0);
    expect(playbackProgress(5, Number.POSITIVE_INFINITY)).toBe(0);
  });
});
