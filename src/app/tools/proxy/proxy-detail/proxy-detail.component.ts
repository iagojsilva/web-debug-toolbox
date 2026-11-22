import { Component, computed, input } from '@angular/core';
import { MessageModule } from 'primeng/message';
import { TabsModule } from 'primeng/tabs';
import { headerValue } from '../proxy-history';
import { HeaderPair, ProxyEntry } from '../proxy.models';
import { ProxyBodyComponent } from './proxy-body.component';

/** Request and response of the selected history entry. */
@Component({
  selector: 'app-proxy-detail',
  imports: [MessageModule, TabsModule, ProxyBodyComponent],
  templateUrl: './proxy-detail.component.html',
  styleUrl: './proxy-detail.component.scss',
})
export class ProxyDetailComponent {
  readonly entry = input<ProxyEntry | null>(null);

  readonly requestType = computed(() => headerValue(this.entry()?.request.headers, 'content-type'));
  readonly responseType = computed(() => headerValue(this.entry()?.response?.headers, 'content-type'));

  trackHeader(index: number, h: HeaderPair): string {
    return `${index}:${h.name}`;
  }
}
