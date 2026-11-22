import { Component, computed, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { CheckboxModule } from 'primeng/checkbox';
import { MessageModule } from 'primeng/message';
import { PanelModule } from 'primeng/panel';
import { RadioButtonModule } from 'primeng/radiobutton';
import { TagModule } from 'primeng/tag';
import { TooltipModule } from 'primeng/tooltip';
import { TOOLS } from '../../core/tool-registry';
import { formatSize, TagSeverity } from '../request-repeater/format';
import { splitCookies } from './swap-parts';
import { SwapperResultComponent } from './swapper-result.component';
import { PART_KIND_LABELS, PART_KINDS, Slot, SwapItem, SwapRequest, SwapStatus } from './swapper.models';
import { SwapperService } from './swapper.service';

const STATUS_TAG: Record<SwapStatus, { label: string; severity: TagSeverity }> = {
  differs: { label: 'differs', severity: 'warn' },
  same: { label: 'same', severity: 'secondary' },
  add: { label: 'add', severity: 'info' },
  remove: { label: 'remove', severity: 'danger' },
};

@Component({
  selector: 'app-swapper',
  imports: [
    FormsModule,
    ButtonModule,
    CheckboxModule,
    MessageModule,
    PanelModule,
    RadioButtonModule,
    TagModule,
    TooltipModule,
    SwapperResultComponent,
  ],
  templateUrl: './swapper.component.html',
  styleUrl: './swapper.component.scss',
})
export class SwapperComponent {
  readonly svc = inject(SwapperService);

  private readonly tool = TOOLS.find((t) => t.id === 'swapper');
  readonly toolName = this.tool?.name ?? 'Swapper';
  readonly toolDescription = this.tool?.description ?? '';
  readonly slotNames: Slot[] = ['A', 'B'];
  readonly statusTag = STATUS_TAG;

  /** Visible rows grouped by kind, in table order. */
  readonly groups = computed(() =>
    PART_KINDS.map((kind) => ({
      kind,
      label: PART_KIND_LABELS[kind],
      items: this.svc.visibleItems().filter((i) => i.kind === kind),
    })).filter((g) => g.items.length > 0),
  );

  /** The request Fire will send, as HTTP text. */
  readonly preview = computed(() => {
    const r = this.svc.swappedRequest();
    if (!r) return '';
    const lines = [`${r.method} ${r.url}`, ...r.headers.map((h) => `${h.name}: ${h.value}`)];
    return lines.join('\n') + (r.body !== null ? `\n\n${r.body}` : '');
  });

  summary(r: SwapRequest): string {
    const cookies = splitCookies(r.headers).length;
    const parts = [`${r.headers.length} headers`, `${cookies} ${cookies === 1 ? 'cookie' : 'cookies'}`];
    if (r.body !== null) parts.push(`body ${formatSize(new TextEncoder().encode(r.body).length)}`);
    return parts.join(' · ');
  }

  /** What checking the row does, for its tooltip. */
  action(i: SwapItem): string {
    const other = this.svc.other();
    switch (i.status) {
      case 'add':
        return `Add ${i.name} from ${other}`;
      case 'remove':
        return `Remove ${i.name} (not in ${other})`;
      default:
        return `Use ${other}'s value`;
    }
  }

  trackItem(_: number, i: SwapItem): string {
    return i.key;
  }
}
