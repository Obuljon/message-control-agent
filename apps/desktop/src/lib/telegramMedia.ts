import type { TelegramClientMessage, TelegramMedia } from "./runtime";

export type MediaPresentation =
  | { type: "none" }
  | { type: "photo"; media: TelegramMedia; showText: boolean }
  | { type: "audio"; media: TelegramMedia; voice: boolean; showText: boolean }
  | { type: "document"; media: TelegramMedia; name: string; showText: boolean }
  | { type: "placeholder"; label: string; showText: boolean };

const PLACEHOLDER_LABELS: Partial<Record<TelegramClientMessage["kind"], string>> = {
  photo: "Photo",
  voice: "Voice message",
  audio: "Audio",
  video: "Video",
  video_note: "Video message",
  animation: "GIF",
  sticker: "Sticker",
  document: "Document",
};

/** Decide how a message's media renders. Text kinds and messages without
 * metadata keep the plain text bubble. */
export function mediaPresentation(message: TelegramClientMessage): MediaPresentation {
  const media = message.media;
  if (message.kind === "text" || message.kind === "unsupported" || !media) {
    return { type: "none" };
  }
  const showText = media.has_caption;
  if (message.kind === "photo") return { type: "photo", media, showText };
  if (message.kind === "voice" || message.kind === "audio") {
    return { type: "audio", media, voice: message.kind === "voice", showText };
  }
  if (message.kind === "document" && media.file) {
    return { type: "document", media, name: message.media_name ?? "Document", showText };
  }
  const base = message.media_name ?? PLACEHOLDER_LABELS[message.kind] ?? "Attachment";
  const details = [
    media.duration_seconds != null ? formatDuration(media.duration_seconds) : null,
    media.file?.size_bytes != null ? formatBytes(media.file.size_bytes) : null,
  ].filter(Boolean);
  return {
    type: "placeholder",
    label: details.length ? `${base} · ${details.join(" · ")}` : base,
    showText,
  };
}

export function formatDuration(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = String(seconds % 60).padStart(2, "0");
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const BASE64 = /^[A-Za-z0-9+/]+={0,2}$/;

/** A data: URL for TDLib's inline JPEG thumbnail, or null when the payload
 * is not plain base64 (defense in depth; Rust already validated it). */
export function minithumbnailSrc(media: TelegramMedia): string | null {
  const data = media.minithumbnail?.jpeg_base64;
  if (!data || data.length % 4 !== 0 || !BASE64.test(data)) return null;
  return `data:image/jpeg;base64,${data}`;
}

/** Resample 0..31 waveform samples to `count` bar heights in 0.1..1. */
export function waveformBars(samples: readonly number[] | null | undefined, count = 40): number[] {
  if (!samples || samples.length === 0) return [];
  return Array.from({ length: count }, (_, index) => {
    const start = Math.floor((index * samples.length) / count);
    const end = Math.max(start + 1, Math.floor(((index + 1) * samples.length) / count));
    const slice = samples.slice(start, end);
    const peak = Math.max(...slice.map((value) => Math.min(31, Math.max(0, value))));
    return Math.max(0.1, peak / 31);
  });
}

/** Display size for a photo bubble, preserving aspect ratio within a box. */
export function fitWithin(
  width: number | null,
  height: number | null,
  maxWidth = 280,
  maxHeight = 320,
): { width: number; height: number } {
  if (!width || !height) return { width: maxWidth, height: Math.round(maxWidth * 0.75) };
  const scale = Math.min(maxWidth / width, maxHeight / height, 1);
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

/** Blob type for downloaded media. Photos are sniffed by the webview; audio
 * keeps the type TDLib declared when it is an audio type. */
export function mediaBlobType(kind: "photo" | "voice" | "audio", mimeType: string | null): string {
  if (kind === "photo") return "image/jpeg";
  const declared = mimeType?.trim().toLowerCase() ?? "";
  if (/^audio\/[a-z0-9.+-]{1,48}$/.test(declared)) return declared;
  return kind === "voice" ? "audio/ogg" : "audio/mpeg";
}

/** 0..1 playback position, guarding against unknown or zero durations. */
export function playbackProgress(currentTime: number, duration: number): number {
  if (!Number.isFinite(duration) || duration <= 0 || !Number.isFinite(currentTime)) return 0;
  return Math.min(1, Math.max(0, currentTime / duration));
}
