import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { InputTextModule } from 'primeng/inputtext';
import { MessageModule } from 'primeng/message';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { TableModule } from 'primeng/table';
import { TagModule } from 'primeng/tag';
import { TooltipModule } from 'primeng/tooltip';
import { TOOLS } from '../../core/tool-registry';
import { TagSeverity } from '../request-repeater/format';
import { Category, Confidence, Finding } from './secret-scanner.models';
import { SecretScannerService } from './secret-scanner.service';

const CONFIDENCE_TAG: Record<Confidence, { label: string; severity: TagSeverity }> = {
  high: { label: 'high', severity: 'danger' },
  medium: { label: 'medium', severity: 'warn' },
  low: { label: 'low', severity: 'secondary' },
};

const CATEGORY_LABEL: Record<Category, string> = {
  secret: 'Secret',
  certificate: 'Certificate',
  deepLink: 'Deep link',
};

@Component({
  selector: 'app-secret-scanner',
  standalone: true,
  imports: [
    FormsModule,
    ButtonModule,
    InputTextModule,
    MessageModule,
    ProgressSpinnerModule,
    TableModule,
    TagModule,
    TooltipModule,
  ],
  templateUrl: './secret-scanner.component.html',
  styleUrl: './secret-scanner.component.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class SecretScannerComponent {
  protected readonly svc = inject(SecretScannerService);

  private readonly tool = TOOLS.find((t) => t.id === 'secret-scanner');
  readonly toolName = this.tool?.name ?? 'Secret Scanner';
  readonly toolDescription = this.tool?.description ?? '';

  /** The tag label and colour for a finding's confidence. */
  tag(f: Finding): { label: string; severity: TagSeverity } {
    return CONFIDENCE_TAG[f.confidence];
  }

  /** Display label for a finding's category. */
  categoryLabel(f: Finding): string {
    return CATEGORY_LABEL[f.category];
  }

  trackFinding(_: number, f: Finding): string {
    return `${f.file}:${f.line}:${f.column}:${f.rule}`;
  }
}
