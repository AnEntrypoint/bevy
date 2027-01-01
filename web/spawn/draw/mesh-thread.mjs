import { hands } from "./mesh-worker.mjs";

const hear = hands((said, moved) => globalThis.postMessage(said, moved));
globalThis.onmessage = ({ data }) => hear(data);
