import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { ANDROID_CONFIG_KEY, loadAndroidConfig, saveAndroidConfig } from './android-apk-config';
import { DEFAULT_ANDROID_CONFIG } from './android-apk.models';

describe('android-apk config', () => {
  it('defaults when nothing or garbage is saved', () => {
    expect(loadAndroidConfig(null)).toEqual(DEFAULT_ANDROID_CONFIG);
    expect(loadAndroidConfig(memoryStorage())).toEqual(DEFAULT_ANDROID_CONFIG);
    expect(loadAndroidConfig(memoryStorage({ [ANDROID_CONFIG_KEY]: '{nope' }))).toEqual(DEFAULT_ANDROID_CONFIG);
  });

  it('round-trips and drops invalid fields', () => {
    const s = memoryStorage();
    const c = {
      outputDir: '~/apks',
      decompiler: 'apktool' as const,
      apktoolJar: '~/apktool.jar',
      showSystem: true,
      addNetworkConfig: false,
      reinstall: true,
    };
    saveAndroidConfig(s, c);
    expect(loadAndroidConfig(s)).toEqual(c);

    s.setItem(ANDROID_CONFIG_KEY, JSON.stringify({ outputDir: 3, decompiler: 'dex2jar', showSystem: 'yes' }));
    expect(loadAndroidConfig(s)).toEqual(DEFAULT_ANDROID_CONFIG);
  });
});
