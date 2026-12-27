export const PAUSES = [1000, 2000, 4000, 8000, 15000, 15000];
const NOT_FETCHED = /^(Failed to fetch|Load failed|NetworkError|error loading dynamically|Importing a module script failed)/i;

export const notFetched = (error) => error instanceof TypeError && NOT_FETCHED.test(error.message);
export const losses = { tell: () => {} };
export const clock = { pause: (ms) => new Promise((done) => setTimeout(done, ms)) };

export async function again(load, what = "", its = clock) {
  for (let turn = 0; ; turn++) {
    try { return await load(); } catch (error) {
      if (!notFetched(error)) throw error;
      if (turn === PAUSES.length) { losses.tell(what || error.message); throw error; }
      await its.pause(PAUSES[turn]);
    }
  }
}
