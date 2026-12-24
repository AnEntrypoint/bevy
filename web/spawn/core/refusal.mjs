export class Refusal extends Error {
  constructor(word, why) {
    super(why);
    this.word = word;
  }
}
