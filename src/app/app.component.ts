import { Component, OnInit, effect, inject, signal } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { ButtonModule } from 'primeng/button';
import { TooltipModule } from 'primeng/tooltip';
import { SettingsService } from './core/settings/settings.service';
import { ThemeService } from './core/theme';
import { SidebarComponent } from './layout/sidebar/sidebar.component';
import { browserStorage, loadSidebarVisible, saveSidebarVisible } from './layout/sidebar-state';

@Component({
  selector: 'app-root',
  imports: [RouterOutlet, ButtonModule, TooltipModule, SidebarComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent implements OnInit {
  private readonly settings = inject(SettingsService);
  /** Created here so the theme is applied before the first render. */
  private readonly theme = inject(ThemeService);

  private readonly storage = browserStorage();

  /** Hidden on first launch; afterwards whatever it was when the app last closed. */
  readonly sidebarVisible = signal(loadSidebarVisible(this.storage));

  constructor() {
    effect(() => saveSidebarVisible(this.storage, this.sidebarVisible()));
  }

  ngOnInit(): void {
    void this.settings.load();
  }
}
