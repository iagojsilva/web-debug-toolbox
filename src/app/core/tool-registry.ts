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
  {
    id: 'proxy',
    name: 'Proxy',
    description: 'Intercepting HTTP(S) proxy: browse through it and inspect every request and response',
    icon: 'pi pi-arrow-right-arrow-left',
    keywords: ['proxy', 'intercept', 'mitm', 'https', 'history', 'browser', 'traffic'],
    loadComponent: () => import('../tools/proxy/proxy.component').then(m => m.ProxyComponent),
  },
  // @tool-registry-end  (scaffold script inserts above this line)
];
