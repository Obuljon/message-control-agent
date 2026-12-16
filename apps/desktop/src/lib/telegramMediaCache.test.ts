import { describe, expect, it } from "vitest";
import { MediaUrlCache, mediaKey } from "./telegramMediaCache";

function cache(limit = 2) {
  let next = 0;
  const revoked: string[] = [];
  const instance = new MediaUrlCache(
    limit,
    () => `blob:${++next}`,
    (url) => revoked.push(url),
  );
  return { instance, revoked };
}

const bytes = () => Promise.resolve(new Uint8Array([1, 2, 3]).buffer);

describe("MediaUrlCache", () => {
  it("shares one request per key and returns cached URLs afterwards", async () => {
    const { instance } = cache();
    let calls = 0;
    const fetcher = () => {
      calls += 1;
      return bytes();
    };
    const [first, second] = await Promise.all([
      instance.load("a", "image/jpeg", fetcher),
      instance.load("a", "image/jpeg", fetcher),
    ]);
    expect(first).toBe(second);
    expect(calls).toBe(1);
    expect(instance.peek("a")).toBe(first);
    await instance.load("a", "image/jpeg", fetcher);
    expect(calls).toBe(1);
  });

  it("does not cache failures so a later call retries", async () => {
    const { instance } = cache();
    await expect(instance.load("a", "image/jpeg", () => Promise.reject(new Error("x")))).rejects.toThrow();
    expect(instance.peek("a")).toBeNull();
    await expect(instance.load("a", "image/jpeg", bytes)).resolves.toBe("blob:1");
  });

  it("evicts and revokes the least recently used URL", async () => {
    const { instance, revoked } = cache(2);
    await instance.load("a", "image/jpeg", bytes);
    await instance.load("b", "image/jpeg", bytes);
    instance.peek("a");
    await instance.load("c", "image/jpeg", bytes);
    expect(instance.peek("b")).toBeNull();
    expect(instance.peek("a")).toBe("blob:1");
    expect(revoked).toEqual(["blob:2"]);
    expect(instance.size).toBe(2);
  });

  it("keys media by account, chat and message", () => {
    expect(mediaKey("acc", "-100", "7")).toBe("acc:-100:7");
  });
});
