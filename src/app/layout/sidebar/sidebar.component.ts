import { Component, computed, inject, output, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink, RouterLinkActive } from '@angular/router';
import { ButtonModule } from 'primeng/button';
import { IconFieldModule } from 'primeng/iconfield';
import { InputIconModule } from 'primeng/inputicon';
import { InputTextModule } from 'primeng/inputtext';
import { TooltipModule } from 'primeng/tooltip';
import { ThemeService } from '../../core/theme';
import { ToolDefinition } from '../../core/tool-definition';
import { TOOLS } from '../../core/tool-registry';

/**
 * Filters tools by name, description and keywords (case-insensitive substring match).
 * An empty / whitespace-only query returns all tools, in registry order.
 */
export function filterTools<T extends Pick<ToolDefinition, 'name' | 'description' | 'keywords'>>(
  tools: ReadonlyArray<T>,
  query: string,
): T[] {
  const q = query.trim().toLowerCase();
  if (q === '') {
    return [...tools];
  }
  return tools.filter(
    (t) =>
      t.name.toLowerCase().includes(q) ||
      t.description.toLowerCase().includes(q) ||
      t.keywords.some((k) => k.toLowerCase().includes(q)),
  );
}

@Component({
  selector: 'app-sidebar',
  imports: [
    FormsModule,
    RouterLink,
    RouterLinkActive,
    ButtonModule,
    IconFieldModule,
    InputIconModule,
    InputTextModule,
    TooltipModule,
  ],
  templateUrl: './sidebar.component.html',
  styleUrl: './sidebar.component.scss',
})
export class SidebarComponent {
  readonly tools = TOOLS;
  readonly theme = inject(ThemeService);
  readonly query = signal('');
  readonly filtered = computed(() => filterTools(this.tools, this.query()));
  /** Emitted by the hide button; the shell owns the visibility. */
  readonly hide = output<void>();
}
