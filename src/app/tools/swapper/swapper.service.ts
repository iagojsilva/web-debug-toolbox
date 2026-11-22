import { Injectable, computed, effect, inject, signal } from '@angular/core';
import { TauriService, toAppError } from '../../core/tauri.service';
import { Comparison, compareResults } from './compare';
import { applySwaps, buildSwapItems, differingKeys } from './swap-parts';
import { SWAPPER_STORAGE, loadSwapper, saveSwapper } from './swapper-persistence';
import { Slot, SwapItem, SwapRequest, SwapperOptions, SwapperResult, SwapperSendRequest } from './swapper.models';

export interface FireResults {
  base: SwapperResult;
  swapped: SwapperResult;
  /** The swapped request as it was fired. */
  sent: SwapRequest;
  comparison: Comparison;
}

/** State of the Swapper (§9). Root-provided: kept while navigating. */
@Injectable({ providedIn: 'root' })
export class SwapperService {
  private readonly tauri = inject(TauriService);
  private readonly storage = inject(SWAPPER_STORAGE);
  private readonly saved = loadSwapper(this.storage);

  readonly slots = signal<Record<Slot, SwapRequest | null>>(this.saved.slots);
  /** The slot being repeated; the other one gives the values. */
  readonly base = signal<Slot>(this.saved.base);
  readonly checked = signal<ReadonlySet<string>>(new Set(this.saved.checked));
  readonly options = signal<SwapperOptions>(this.saved.options);
  readonly hideIdentical = signal(true);

  readonly running = signal(false);
  readonly error = signal<string | null>(null);
  readonly results = signal<FireResults | null>(null);

  readonly other = computed<Slot>(() => (this.base() === 'A' ? 'B' : 'A'));
  readonly baseRequest = computed(() => this.slots()[this.base()]);
  readonly otherRequest = computed(() => this.slots()[this.other()]);
  readonly ready = computed(() => this.baseRequest() !== null && this.otherRequest() !== null);

  readonly items = computed<SwapItem[]>(() => {
    const base = this.baseRequest();
    const other = this.otherRequest();
    return base && other ? buildSwapItems(base, other) : [];
  });
  readonly visibleItems = computed(() => {
    const checked = this.checked();
    // Identical rows stay visible once checked.
    return this.hideIdentical() ? this.items().filter((i) => i.status !== 'same' || checked.has(i.key)) : this.items();
  });
  readonly identicalCount = computed(() => this.items().filter((i) => i.status === 'same').length);
  /** Checked keys that exist in the current items. */
  readonly checkedCount = computed(() => this.items().filter((i) => this.checked().has(i.key)).length);
  /** The request Fire sends (the base with the checked values swapped in). */
  readonly swappedRequest = computed<SwapRequest | null>(() => {
    const base = this.baseRequest();
    return base ? applySwaps(base, this.items(), this.checked()) : null;
  });

  constructor() {
    effect(() =>
      saveSwapper(this.storage, {
        slots: this.slots(),
        base: this.base(),
        checked: [...this.checked()],
        options: this.options(),
      }),
    );
  }

  /** Puts a request into a slot (from the Proxy). Clears the checks and the last results. */
  setSlot(slot: Slot, request: SwapRequest): void {
    this.slots.update((s) => ({ ...s, [slot]: request }));
    this.resetChoices();
  }

  clearSlot(slot: Slot): void {
    this.slots.update((s) => ({ ...s, [slot]: null }));
    this.resetChoices();
  }

  setBase(slot: Slot): void {
    if (slot === this.base()) return;
    this.base.set(slot);
    this.resetChoices();
  }

  private resetChoices(): void {
    this.checked.set(new Set());
    this.results.set(null);
    this.error.set(null);
  }

  toggle(key: string, on?: boolean): void {
    this.checked.update((c) => {
      const next = new Set(c);
      if (on ?? !next.has(key)) next.add(key);
      else next.delete(key);
      return next;
    });
  }

  checkDiffering(): void {
    this.checked.set(new Set(differingKeys(this.items())));
  }

  clearChecks(): void {
    this.checked.set(new Set());
  }

  setOption<K extends keyof SwapperOptions>(key: K, value: SwapperOptions[K]): void {
    this.options.update((o) => ({ ...o, [key]: value }));
  }

  /** Sends the swapped request and the unchanged base in parallel. */
  async fire(): Promise<void> {
    const base = this.baseRequest();
    const swapped = this.swappedRequest();
    if (!base || !swapped || !this.ready() || this.running()) return;
    this.running.set(true);
    this.error.set(null);
    try {
      const [b, s] = await Promise.all([this.send(base), this.send(swapped)]);
      this.results.set({ base: b, swapped: s, sent: swapped, comparison: compareResults(b, s) });
    } catch (e) {
      this.error.set(toAppError(e).message);
    } finally {
      this.running.set(false);
    }
  }

  private send(r: SwapRequest): Promise<SwapperResult> {
    const request: SwapperSendRequest = {
      method: r.method,
      url: r.url,
      headers: r.headers,
      body: r.body,
      ...this.options(),
    };
    return this.tauri.invoke<SwapperResult>('swapper_send', { request });
  }
}
