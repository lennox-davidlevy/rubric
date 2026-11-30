// The cursor waits for the page. A cursor sent after an edit that adds or
// takes away lines counts its line in the new text, while the page still
// has the old one's markers: followed then, the page scrolls to the wrong
// block, or to its top when the line falls before the first marker. So a
// cursor for a page whose count of lines differs from the one the page was
// drawn from is held until Hugo has built the new one, or `ms` has passed.
// An edit inside a line holds nothing.

export class CursorHold {
  #send: (body: string) => void;
  #ms: number;
  // By page (its file as Hugo knows it): the count of lines the page shows,
  // and the count written to content/ that Hugo has not built yet.
  #shown = new Map<string, number>();
  #written = new Map<string, number>();
  #held: { source: string; body: string; lines: number; timer: ReturnType<typeof setTimeout> } | undefined;

  constructor(send: (body: string) => void, ms = 3000) {
    this.#send = send;
    this.#ms = ms;
  }

  cursor(source: string, body: string, lines: number): void {
    const shown = this.#shown.get(source);
    if (shown === undefined || shown === lines) {
      this.#drop();
      this.#send(body);
      return;
    }
    // A later cursor takes the held one's place; the time counts from the first.
    const timer = this.#held?.timer ?? setTimeout(() => this.#release(true), this.#ms);
    this.#held = { source, body, lines, timer };
  }

  // A page's text was drawn into content/: `changed` when the file Hugo
  // reads is new, so the page has it only once Hugo has built it.
  wrote(source: string, lines: number, changed: boolean): void {
    if (changed) this.#written.set(source, lines);
    else if (!this.#written.has(source)) {
      this.#shown.set(source, lines);
      this.#release(false);
    }
  }

  // Hugo finished a build: what was written is on the page.
  built(): void {
    for (const [source, lines] of this.#written) this.#shown.set(source, lines);
    this.#written.clear();
    this.#release(false);
  }

  // The count of lines the page on screen was drawn from, when known.
  drawn(source: string): number | undefined {
    return this.#shown.get(source);
  }

  stop(): void {
    this.#drop();
  }

  #release(anyway: boolean): void {
    const h = this.#held;
    if (!h || (!anyway && this.#shown.get(h.source) !== h.lines)) return;
    this.#drop();
    this.#send(h.body);
  }

  #drop(): void {
    if (this.#held) clearTimeout(this.#held.timer);
    this.#held = undefined;
  }
}
