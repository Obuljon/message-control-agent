// In-memory cache of object URLs for downloaded Telegram media. The bytes
// themselves are cached encrypted by the desktop shell; this only avoids
// re-requesting them while the chat stays open. Presentation state only.

export type MediaFetcher = () => Promise<ArrayBuffer>;

type Entry = { url: string; lastUsed: number };

export class MediaUrlCache {
  private readonly entries = new Map<string, Entry>();
  private readonly pending = new Map<string, Promise<string>>();
  private clock = 0;

  constructor(
    private readonly limit: number,
    private readonly createUrl: (blob: Blob) => string = (blob) => URL.createObjectURL(blob),
    private readonly revokeUrl: (url: string) => void = (url) => URL.revokeObjectURL(url),
  ) {}

  get size(): number {
    return this.entries.size;
  }

  peek(key: string): string | null {
    const entry = this.entries.get(key);
    if (!entry) return null;
    entry.lastUsed = ++this.clock;
    return entry.url;
  }

  /** Resolves to an object URL, sharing one request per key. Failed loads are
   * not cached, so a later call retries. */
  load(key: string, type: string, fetcher: MediaFetcher): Promise<string> {
    const cached = this.peek(key);
    if (cached) return Promise.resolve(cached);
    const inflight = this.pending.get(key);
    if (inflight) return inflight;
    const request = fetcher()
      .then((bytes) => {
        const url = this.createUrl(new Blob([bytes], { type }));
        this.entries.set(key, { url, lastUsed: ++this.clock });
        this.evict();
        return url;
      })
      .finally(() => this.pending.delete(key));
    this.pending.set(key, request);
    return request;
  }

  clear(): void {
    for (const entry of this.entries.values()) this.revokeUrl(entry.url);
    this.entries.clear();
  }

  private evict(): void {
    while (this.entries.size > this.limit) {
      let oldestKey: string | null = null;
      let oldest = Infinity;
      for (const [key, entry] of this.entries) {
        if (entry.lastUsed < oldest) {
          oldest = entry.lastUsed;
          oldestKey = key;
        }
      }
      if (oldestKey === null) return;
      const entry = this.entries.get(oldestKey);
      this.entries.delete(oldestKey);
      if (entry) this.revokeUrl(entry.url);
    }
  }
}

export function mediaKey(accountId: string, chatId: string, messageId: string): string {
  return `${accountId}:${chatId}:${messageId}`;
}

/** Shared by every chat bubble. Revoked URLs are only those evicted, which no
 * longer belong to a rendered bubble. */
export const telegramMediaUrls = new MediaUrlCache(150);
