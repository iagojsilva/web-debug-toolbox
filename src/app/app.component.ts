import { Component, OnInit, inject, signal } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { ButtonModule } from 'primeng/button';
import { TooltipModule } from 'primeng/tooltip';
import { SettingsService } from './core/settings/settings.service';
import { SidebarComponent } from './layout/sidebar/sidebar.component';

@Component({
  selector: 'app-root',
  imports: [RouterOutlet, ButtonModule, TooltipModule, SidebarComponent],
  templateUrl: './app.component.html',
  styleUrl: './app.component.scss',
})
export class AppComponent implements OnInit {
  private readonly settings = inject(SettingsService);

  /** The sidebar starts hidden; not saved across restarts. */
  readonly sidebarVisible = signal(false);

  ngOnInit(): void {
    void this.settings.load();
  }
}
