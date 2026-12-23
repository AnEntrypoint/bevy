const FLOOR = 2500;
const FIRST = 16000;
const WINDOW_S = 10;
const RTT_KEPT_MS = 20000;
const QUEUE_MS = 120;
const LEAST_FLIGHT = 3600;
const STARTUP_GAIN = 2;
const GAINS = [1.25, 0.8, 1, 1, 1, 1, 1, 1];
const LOSS_LIMIT = 0.25;

export class Pace {
  constructor(now, limit = 200000) {
    this.limit = limit;
    this.rates = new Float64Array(WINDOW_S);
    this.second = Math.floor(now / 1000);
    this.rate = FIRST;
    this.startup = true;
    this.stalls = 0;
    this.full = 0;
    this.rtt = 0;
    this.least = 0;
    this.leastAt = now;
    this.delivered = 0;
    this.deliveredAt = now;
    this.flying = 0;
    this.tokens = 2400;
    this.last = now;
    this.turn = 0;
    this.turnAt = now;
    this.hungry = false;
    this.sent = 0;
    this.lost = 0;
  }

  refill(now) {
    const passed = Math.min(250, Math.max(0, now - this.last));
    this.last = now;
    if (now - this.turnAt > Math.max(100, this.least)) {
      this.turnAt = now;
      this.turn = (this.turn + 1) % GAINS.length;
      this.judgeStart();
    }
    const gain = this.startup ? STARTUP_GAIN : GAINS[this.turn];
    const speed = Math.min(this.limit, this.rate * gain);
    this.tokens = Math.min(this.tokens + (speed * passed) / 1000, Math.max(2400, speed * 0.1));
  }

  judgeStart() {
    if (!this.startup || !this.hungry || this.delivered === 0) return;
    if (this.rate > this.full * 1.2) {
      this.full = this.rate;
      this.stalls = 0;
    } else {
      this.stalls += 1;
      if (this.stalls >= 4) this.startup = false;
    }
  }

  get room() {
    const flight = Math.max(LEAST_FLIGHT, (this.rate * (this.least + QUEUE_MS) * (this.startup ? 2 : 1.25)) / 1000);
    return Math.min(this.tokens, flight - this.flying);
  }

  spend(packet, now) {
    if (this.flying === 0) this.deliveredAt = now;
    this.tokens -= packet.size;
    this.flying += packet.size;
    this.sent += packet.size;
    packet.at = now;
    packet.delivered = this.delivered;
    packet.deliveredAt = this.deliveredAt;
    packet.hungry = this.hungry;
  }

  heard(packet, now) {
    this.flying -= packet.size;
    this.delivered += packet.size;
    this.deliveredAt = now;
    const rtt = now - packet.at;
    this.rtt = this.rtt === 0 ? rtt : this.rtt * 0.9 + rtt * 0.1;
    if (this.least === 0 || rtt <= this.least || now - this.leastAt > RTT_KEPT_MS) {
      this.least = rtt;
      this.leastAt = now;
    }
    const span = Math.max(now - packet.deliveredAt, now - packet.at, 1);
    this.sample(((this.delivered - packet.delivered) * 1000) / span, packet.hungry, now);
  }

  sample(rate, hungry, now) {
    const second = Math.floor(now / 1000);
    if (hungry) {
      for (let step = Math.max(this.second + 1, second - WINDOW_S + 1); step <= second; step += 1) this.rates[step % WINDOW_S] = 0;
      this.second = second;
      const slot = second % WINDOW_S;
      if (rate > this.rates[slot]) this.rates[slot] = rate;
      let best = 0;
      for (let i = 0; i < WINDOW_S; i += 1) best = Math.max(best, this.rates[i]);
      this.rate = Math.min(this.limit, Math.max(FLOOR, this.startup ? Math.max(best, this.rate) : best));
    } else if (rate > this.rate) {
      this.rate = Math.min(this.limit, rate);
    }
  }

  missed(packet) {
    this.flying -= packet.size;
    this.lost = this.lost * 0.95 + 0.05;
    if (this.startup && this.lost > LOSS_LIMIT) this.startup = false;
  }

  calm() {
    this.lost *= 0.95;
  }
}
