import { Type } from '@angular/core';

export interface ToolDefinition {
  id: string; // kebab-case, unique; used in route /tools/:id
  name: string;
  description: string;
  icon: string; // primeicons class, e.g. 'pi pi-replay'
  keywords: string[];
  loadComponent: () => Promise<Type<unknown>>;
}
