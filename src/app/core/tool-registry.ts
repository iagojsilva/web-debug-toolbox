import { ToolDefinition } from './tool-definition';

export const TOOLS: ToolDefinition[] = [
  {
    id: 'request-repeater',
    name: 'Request Repeater',
    description: 'Send a GET, POST or DELETE request for each value substituted into a URL template',
    icon: 'pi pi-replay',
    keywords: ['http', 'get', 'fuzz', 'repeat', 'request'],
    loadComponent: () =>
      import('../tools/request-repeater/request-repeater.component')
        .then(m => m.RequestRepeaterComponent),
  },
  // @tool-registry-end  (scaffold script inserts above this line)
];
