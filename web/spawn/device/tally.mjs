export const tally = { to: null };

export async function bytesOf(url, answer) {
  const heard = tally.to;
  if (heard === null || !answer.body) return new Uint8Array(await answer.arrayBuffer());
  const said = Number(answer.headers.get("content-length")) || 0, reader = answer.body.getReader(), chunks = [];
  let got = 0;
  for (let next = await reader.read(); !next.done; next = await reader.read()) {
    chunks.push(next.value);
    got += next.value.byteLength;
    tally.to?.(url, got, said, false);
  }
  const bytes = new Uint8Array(got);
  chunks.reduce((at, chunk) => (bytes.set(chunk, at), at + chunk.byteLength), 0);
  tally.to?.(url, got, said || got, true);
  return bytes;
}
