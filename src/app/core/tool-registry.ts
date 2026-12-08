import { ToolDefinition } from './tool-definition';

export const TOOLS: ToolDefinition[] = [
  {
    id: 'proxy',
    name: 'Proxy',
    description: 'Intercepting HTTP(S) proxy: browse through it and inspect every request and response',
    icon: 'pi pi-arrow-right-arrow-left',
    keywords: ['proxy', 'intercept', 'mitm', 'https', 'history', 'browser', 'traffic'],
    loadComponent: () => import('../tools/proxy/proxy.component').then(m => m.ProxyComponent),
  },
  {
    id: 'request-repeater',
    name: 'Request Repeater',
    description: 'Send an HTTP request for each value substituted into a URL template',
    icon: 'pi pi-replay',
    keywords: ['http', 'get', 'fuzz', 'repeat', 'request'],
    loadComponent: () =>
      import('../tools/request-repeater/request-repeater.component')
        .then(m => m.RequestRepeaterComponent),
  },
  {
    id: 'swapper',
    name: 'Swapper',
    description: 'Repeat a request with some of its values (cookies, headers, parameters…) taken from another request',
    icon: 'pi pi-sync',
    keywords: ['swap', 'idor', 'authorization', 'session', 'cookie', 'compare', 'access control'],
    loadComponent: () => import('../tools/swapper/swapper.component').then((m) => m.SwapperComponent),
  },
  {
    id: 'android-apk',
    name: 'Android APKs',
    description: 'Connect to an Android device with adb, pull an app\'s APKs, decompile them and open the code in VS Code',
    icon: 'pi pi-android',
    keywords: ['android', 'apk', 'adb', 'decompile', 'apktool', 'jadx', 'mobile', 'reverse', 'vscode'],
    loadComponent: () =>
      import('../tools/android-apk/android-apk.component').then((m) => m.AndroidApkComponent),
  },
  {
    id: 'secret-scanner',
    name: 'Secret Scanner',
    description: 'Scan a folder for leaked credentials: known key formats, plus high-entropy strings near secret-like keywords',
    icon: 'pi pi-key',
    keywords: ['secret', 'scan', 'credentials', 'api key', 'token', 'password', 'leak', 'entropy', 'aws', 'github', 'stripe'],
    loadComponent: () =>
      import('../tools/secret-scanner/secret-scanner.component').then((m) => m.SecretScannerComponent),
  },
  // @tool-registry-end  (scaffold script inserts above this line)
];
