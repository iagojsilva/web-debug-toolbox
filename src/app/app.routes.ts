import { Routes } from '@angular/router';
import { TOOLS } from './core/tool-registry';

export const routes: Routes = [
  { path: '', pathMatch: 'full', redirectTo: `tools/${TOOLS[0].id}` },
  ...TOOLS.map((tool) => ({
    path: `tools/${tool.id}`,
    title: `${tool.name} · Web Debug Toolbox`,
    loadComponent: tool.loadComponent,
  })),
  {
    path: 'settings',
    title: 'Settings · Web Debug Toolbox',
    loadComponent: () =>
      import('./core/settings/settings-page.component').then((m) => m.SettingsPageComponent),
  },
  { path: '**', redirectTo: '' },
];
