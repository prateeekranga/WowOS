import { describe, expect, it } from 'vitest';
import { settingCodes, settingProblem } from './setting-error';
import { en } from './strings/en';

describe('settingProblem', () => {
  it('turns each code the core sends into its sentence', () => {
    expect(settingProblem('start-at-login:safe')).toBe(en['settings.startAtLogin.safe']);
    expect(settingProblem('start-at-login:build-output')).toBe(en['settings.startAtLogin.buildOutput']);
    expect(settingProblem('start-at-login:registry')).toBe(en['settings.startAtLogin.registry']);
  });

  it('turns the two codes of the taskbar trial into their sentences', () => {
    expect(settingProblem('taskbar-trial:starting')).toBe(en['settings.taskbar.starting']);
    expect(settingProblem(new Error('taskbar-trial:over'))).toBe(en['settings.taskbar.over']);
  });

  it('turns the codes that came with 0.3.0 into plain sentences, for a setting and for a settings file', () => {
    expect(settingProblem('web-address')).toBe(en['settings.webAddress.refused']);
    expect(settingProblem('wallpaper:no-folder')).toBe(en['settings.wallpaper.noFolder']);
    for (const code of ['file:not-ours', 'file:newer', 'file:too-large', 'busy', 'failed']) {
      expect(settingProblem(code), code).not.toBe(code);
    }
    expect(settingProblem(new Error('file:newer'))).toBe(en['settings.file.newer']);
  });

  it('has a sentence, and not a code, for every entry of the table', () => {
    for (const [code, key] of Object.entries(settingCodes)) {
      expect(en[key].length).toBeGreaterThan(20);
      expect(en[key]).not.toContain(code);
    }
  });

  it('has no sentence for the answers that only Search and the App Grid get, which catch them and show nothing', () => {
    for (const code of ['stale', 'off', 'gone', 'not learned', 'not an app', 'too many']) {
      expect(Object.hasOwn(settingCodes, code), code).toBe(false);
      expect(settingProblem(code), code).toBe(code);
    }
  });

  it('shows any other text as it is', () => {
    expect(settingProblem('Something else went wrong')).toBe('Something else went wrong');
    expect(settingProblem('start-at-login:new-reason')).toBe('start-at-login:new-reason');
  });

  it('reads the message of an Error', () => {
    expect(settingProblem(new Error('start-at-login:registry'))).toBe(en['settings.startAtLogin.registry']);
    expect(settingProblem(new Error('plain'))).toBe('plain');
  });

  it('ignores white space round a code', () => {
    expect(settingProblem('  start-at-login:safe\n')).toBe(en['settings.startAtLogin.safe']);
  });

  it('does not mistake a property of Object for a code', () => {
    expect(settingProblem('constructor')).toBe('constructor');
    expect(settingProblem('toString')).toBe('toString');
  });

  it('copes with values that are not text', () => {
    expect(settingProblem(undefined)).toBe('undefined');
    expect(settingProblem(42)).toBe('42');
  });
});
