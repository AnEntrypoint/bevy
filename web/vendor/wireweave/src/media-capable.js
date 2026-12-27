const NOTHING_TO_SEND_OR_HEAR = { getSenders: () => [], getReceivers: () => [], addTransceiver: () => null, addTrack: () => null };

const refusesMedia = (pc) => {
  try { pc.getSenders?.(); return false; } catch { return true; }
};

export const limitToData = (pc) => {
  if (!refusesMedia(pc)) return false;
  Object.assign(pc, NOTHING_TO_SEND_OR_HEAR);
  return true;
};
